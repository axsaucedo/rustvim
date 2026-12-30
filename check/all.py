"""The checks side by side, or with "quick" only those that belong to the files that differ from main, or with "test-all" every one there is. What each part prints is in tmp/all."""
import glob, os, re, signal, subprocess, sys, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT + "/check")
import tui

COUNT, DONE = 3000, 99.5  # fresh cases against Neovim, and how many of a hundred have to agree, from adrs/checks.md
LIMIT = 900  # seconds for a part, many times what the slowest needs, since the machine is shared. test-all has longer parts and gives each twice that
PY = [sys.executable]
os.environ.pop("CARGO_BUILD_TARGET", None)  # it would put the outside program into another folder, as in the Makefile
NICE = ["nice", "-n", "10"]
EMBED = ROOT + "/target/embed"


def cargo(*a): return ["cargo", "--config", "build.jobs=2", *a]


# The parts that wait for a screen measure time, so only the others give way to other work.
ENGINE = {"replayed": NICE + PY + ["check/check.py", "test"]}
QUICK = {"replayed": NICE + PY + ["check/check.py", "test", "--quick"]}
PARITY = {"parity": NICE + PY + ["check/check.py", "parity", "--count", str(COUNT)]}
SCREEN = {"screen " + g: PY + ["check/tui.py"] for g in ["beside_neovim"] + [g.__name__ for g in tui.RULES]}
APART = {"holdout engine": NICE + PY + ["holdout/run.py", "--brief", *sorted(glob.glob(ROOT + "/holdout/*.json"))],
         "holdout embed": NICE + ["sh", "-c", " ".join(cargo("build", "--release", "--quiet", "--offline", "--manifest-path", "holdout/embed/Cargo.toml", "--target-dir", EMBED)) + " && " + EMBED + "/release/embed --brief"]}
# The words are looked for in "GROUP NAME", so a part may take a check of another group too, and none is left out.
SOURCES = next(l for l in open(ROOT + "/holdout/tui.py") if l.startswith("SOURCES = "))
GROUPS = re.findall(r"'(\w+)': ", SOURCES)
if not GROUPS or not SOURCES.rstrip().endswith("}"): sys.exit("the groups of the screen checks are not all on 1 line of holdout/tui.py")
APART_SCREEN = {"holdout screen: " + g: PY + ["holdout/tui.py", "--brief", "--only", g + " "] for g in GROUPS}
# What make all leaves out. Those of REST_SCREEN are timed as the screens are.
REST = {"patterns": NICE + PY + ["check/check.py", "patterns", "--count", str(COUNT)], "prove": NICE + PY + ["check/prove.py"], "stress": NICE + PY + ["check/stress.py", "60"],
        "holdout against Neovim": NICE + PY + ["holdout/run.py", "--brief", "--reference", *sorted(glob.glob(ROOT + "/holdout/*.json"))]}
REST_SCREEN = {"holdout screens over Neovim": PY + ["holdout/tui.py", "--brief", "--program", ROOT + "/holdout/standin.py"], "holdout emulator against Neovim": PY + ["holdout/tui.py", "--prove"], "holdout faults": PY + ["holdout/tui.py", "--faults"]}
LINT = {"lint": NICE + ["make", "lint"]}
FORMAT = {"format": NICE + ["cargo", "fmt", "--check", "--", "--color", "never"], "forbidden": NICE + PY + ["check/lint.py"]}


def git(*a): return [f for f in subprocess.run(["git", "-C", ROOT, *a], capture_output=True, text=True, check=True).stdout.split("\0") if f]


def changed():
    """Also what is not committed, and both names of a file that moved."""
    base = git("merge-base", "origin/main", "HEAD")[0].strip()
    return git("diff", "-z", "--name-only", "--no-renames", base) + git("ls-files", "-z", "-o", "--exclude-standard")


# What no check of the engine or the screen reads. Any other file that is not known here plays both, so a new one is never without a check.
PROSE = ("docs/", "adrs/", ".github/copilot-instructions.md", "README.md", "WALKTHROUGH.md", "FORBIDDEN.md", "AGENTS.md", "CLAUDE.md", "LICENSE", "NOTICE", ".gitignore")


def belong(files):
    def some(*starts): return any(f.startswith(starts) for f in files)
    parts = dict(FORMAT) if files else {}
    # The screen shows the engine, so what can change the engine's answer can change the screen.
    if any(not f.startswith(PROSE + ("tui/", "check/tui.py", "holdout/")) for f in files): parts |= QUICK | SCREEN
    if some("tui/", "check/tui.py"): parts |= SCREEN
    if some("holdout/"): parts |= APART | APART_SCREEN
    return parts


def stamp():
    """When each file that a check can depend on was last written."""
    return {f: os.path.lexists(ROOT + "/" + f) and os.lstat(ROOT + "/" + f).st_mtime_ns for f in git("ls-files", "-z", "-c", "-o", "--exclude-standard") if not f.startswith(PROSE)}


def red(name, code, out):
    if code: return "exit %d" % code
    if "\x1b" in out: return "an escape code in its output"
    if name == "patterns":
        n = re.search(r"that match, (\d+) of (\d+)\. Without a match (\d+) of (\d+)", out)
        if not n: return "it did not finish"
        good, all_ = int(n[1]) + int(n[3]), int(n[2]) + int(n[4])
        if not int(n[2]) or 100 * good < DONE * all_: return "%d of %d agree and not %s%%" % (good, all_, DONE)
    if name == "parity":
        rate = re.search(r"^OVERALL +([\d.]+)%", out, re.M)
        if not rate: return "it did not finish"
        if float(rate[1]) < DONE: return "%s%% agree and not %s%%" % (rate[1], DONE)
        steps = re.search(r"(\d+) of (\d+) steps agree", out)
        if not steps or steps[1] != steps[2] or steps[2] == "0": return "real sessions: " + (steps[0] if steps else "no steps")
        # A broken command is few cases of all. By chance a row misses one of its eight or so.
        rows = [(int(a), int(b), row) for a, b, row in re.findall(r"^ +[\d.]+% +(\d+) of (\d+) +\S+ +\S+ +(.+)$", out, re.M)]
        broken = [row for a, b, row in rows if b >= 4 and 2 * a <= b]
        if broken: return "half or more is wrong in " + ", ".join(broken)
        low = [f for a, b, f in re.findall(r"^ +[\d.]+% +(\d+) of (\d+) +(\S+)$", out, re.M) if int(b) >= 20 and int(a) < 0.9 * int(b)]
        if low: return "fewer than 90% agree in the family " + ", ".join(low)


def stop(p):
    """With all that it started, since a program that hangs hears nothing of the end of its script."""
    try: os.killpg(p.pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError): pass  # it has ended


def main(mode):
    quick, every = mode == "quick", mode == "test-all"
    limit = 2 * LIMIT if every else LIMIT
    subprocess.run(["make", "dates"], cwd=ROOT, check=True)  # before the stamp, since it writes
    start, old, before = time.time(), ROOT + "/tmp/all", stamp()
    parts = belong(changed()) if quick else {**LINT, **ENGINE, **PARITY, **SCREEN, **APART, **APART_SCREEN}
    if not parts: return print("Nothing differs from main.")
    batches, jobs = [(parts, len(parts))], os.environ.get("JOBS", "6")  # what runs side by side, how many at most, and the processes of a part
    if every:
        timed = {**SCREEN, **APART_SCREEN, **REST_SCREEN}
        parts = {**{n: c for n, c in parts.items() if n not in timed}, **REST}
        batches, jobs, parts = [(parts, int(os.environ.get("JOBS", "4"))), (timed, 1)], "2", {**parts, **timed}
    os.makedirs(old, exist_ok=True)
    for f in glob.glob(old + "/*"): os.unlink(f)
    if subprocess.run(NICE + ["make", "build"] + ([] if quick else ["debug"]), cwd=ROOT).returncode:
        return print("RED: it does not build, so 0 parts passed, 0 failed, %d did not run" % len(parts)) or 1
    print("%4d s  built" % (time.time() - start), flush=True)
    for s in (signal.SIGTERM, signal.SIGHUP): signal.signal(s, lambda *_: sys.exit(1))
    runs, bad = {}, []
    try:
        for batch, most in batches:
            todo = list(batch.items())
            while todo or runs:
                while todo and len(runs) < most:
                    name, cmd = todo.pop(0)
                    env = {**os.environ, "JOBS": jobs, "PYTHONUNBUFFERED": "1", "PY": sys.executable, "ONLY": name.split()[1] if name in SCREEN else "none", "ENGINE": ""}  # else check/compare.py would ask that engine and not the built one
                    log = open("%s/%s" % (old, name.replace(" ", "-").replace(":", "")), "w+", errors="backslashreplace")
                    runs[name] = (subprocess.Popen(cmd, cwd=ROOT, env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT, start_new_session=True), log, time.time())
                for name, (p, log, begun) in list(runs.items()):
                    late = p.poll() is None
                    if late and time.time() - begun < limit: continue
                    stop(p); p.wait(); log.seek(0); out = log.read(); del runs[name]
                    why = "no end after %d s" % limit if late else red(name, p.returncode, out)
                    if every and not why and "NOT BUILT: " in out: why = "a phase is not built, so its checks did not count"
                    print("%4d s  %s%s" % (time.time() - start, name, ": RED, " + why if why else ""), flush=True)
                    if why: bad.append(name); print(out[-3000:])
                    else: print("".join("        %s\n" % l for l in re.findall(r"^(?:OVERALL|ACCEPTED|seed \S+: .* of the patterns).*", out, re.M)), end="")
                time.sleep(0.05)
    finally:
        for p, *_ in runs.values(): stop(p)
    count = ". %d parts passed, %d failed, 0 did not run" % (len(parts) - len(bad), len(bad)) if every else ""
    after = stamp(); moved = [f for f in sorted(set(before) | set(after)) if before.get(f) != after.get(f)]
    if moved: bad.append("written while this ran, so play it again: " + ", ".join(moved[:5]))
    left = {"quick": ", without Neovim, clippy, the documentation, the stress, and the holdout unless it differs", "": ", all but what make test-all adds"}.get(mode, "")
    print("%4d s  %s%s" % (time.time() - start, "RED: " + ", ".join(bad) if bad else "all %d parts are green%s" % (len(parts), left), count))
    return bool(bad)


if __name__ == "__main__": sys.exit(main("".join(sys.argv[1:])))
