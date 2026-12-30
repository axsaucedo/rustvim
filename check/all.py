"""Every check side by side, or with "quick" only those that belong to the files that differ from main. What each part prints is in tmp/all."""
import glob, os, re, signal, subprocess, sys, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT + "/check")
import tui

COUNT, DONE = 3000, 99.5  # fresh cases against Neovim, and how many of a hundred have to agree, from adrs/checks.md
LIMIT = 900  # seconds for a part, many times what the slowest needs, since the machine is shared
PY = [sys.executable]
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
GROUPS = re.findall(r"'(\w+)': ", next(l for l in open(ROOT + "/holdout/tui.py") if l.startswith("SOURCES = ")))
APART_SCREEN = {"holdout screen: " + g: PY + ["holdout/tui.py", "--brief", "--only", g + " "] for g in GROUPS}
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


def fresh():
    """Cargo goes by the date of a file, so one that was moved or copied here with an old date would not be built."""
    try: built = min(os.stat(ROOT + "/target/release/" + b).st_mtime for b in ("replay", "rustvim"))
    except FileNotFoundError: return
    for f in glob.glob(ROOT + "/engine/**/*.rs", recursive=True) + glob.glob(ROOT + "/tui/**/*.rs", recursive=True):
        s = os.stat(f)
        if s.st_mtime <= built < s.st_ctime: os.utime(f)


def red(name, code, out):
    if code: return "exit %d" % code
    if "\x1b" in out: return "an escape code in its output"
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


def main(quick):
    fresh()
    start, old, before = time.time(), ROOT + "/tmp/all", stamp()
    files = changed() if quick else []
    parts = belong(files) if quick else {**LINT, **ENGINE, **PARITY, **SCREEN, **APART, **APART_SCREEN}
    if not parts: return print("Nothing differs from main.")
    os.makedirs(old, exist_ok=True)
    for f in glob.glob(old + "/*"): os.unlink(f)
    if subprocess.run(NICE + ["make", "build"] + ([] if quick else ["debug"]), cwd=ROOT).returncode: return 1
    print("%4d s  built" % (time.time() - start), flush=True)
    for s in (signal.SIGTERM, signal.SIGHUP): signal.signal(s, lambda *_: sys.exit(1))
    runs, bad = {}, []
    try:
        for name, cmd in parts.items():
            env = {**os.environ, "JOBS": os.environ.get("JOBS", "6"), "PYTHONUNBUFFERED": "1", "ONLY": name.split()[1] if name in SCREEN else "none", "ENGINE": ""}  # else check/compare.py would ask that engine and not the built one
            log = open("%s/%s" % (old, name.replace(" ", "-").replace(":", "")), "w+", errors="backslashreplace")
            runs[name] = (subprocess.Popen(cmd, cwd=ROOT, env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT, start_new_session=True), log)
        begun = time.time()
        while runs:
            for name, (p, log) in list(runs.items()):
                late = p.poll() is None
                if late and time.time() - begun < LIMIT: continue
                stop(p); p.wait(); log.seek(0); out = log.read(); del runs[name]
                why = "no end after %d s" % LIMIT if late else red(name, p.returncode, out)
                print("%4d s  %s%s" % (time.time() - start, name, ": RED, " + why if why else ""), flush=True)
                if why: bad.append(name); print(out[-3000:])
                elif name == "parity": print("        " + re.search(r"^OVERALL.*", out, re.M)[0])
            time.sleep(0.05)
    finally:
        for p, _ in runs.values(): stop(p)
    after = stamp(); moved = [f for f in sorted(set(before) | set(after)) if before.get(f) != after.get(f)]
    if moved: bad.append("written while this ran, so play it again: " + ", ".join(moved[:5]))
    print("%4d s  %s" % (time.time() - start, "RED: " + ", ".join(bad) if bad else "all %d parts are green%s" % (len(parts), ", and make all plays the rest" if quick else "")))
    return bool(bad)


if __name__ == "__main__": sys.exit(main(sys.argv[1:] == ["quick"]))
