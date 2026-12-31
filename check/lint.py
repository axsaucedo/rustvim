"""Enforces FORBIDDEN.md, that every Python file can be read, and that output to a pipe has no escape codes."""
import ast, glob, os, re, subprocess, sys, tomllib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
bad = []


def deps(t): return {n for k, v in t.items() if isinstance(v, dict) for n in (v if k.endswith("dependencies") else deps(v))}


names = set(re.findall(r"`([^`]+)`", next(l for l in open(ROOT + "/FORBIDDEN.md") if l.startswith("- Never, in any crate"))))
for crate, allowed in (("engine", set()), ("tui", {"rustvim-engine", "crossterm", "signal-hook"})):
    if not os.path.exists("%s/%s/Cargo.toml" % (ROOT, crate)): continue
    extra = deps(tomllib.load(open("%s/%s/Cargo.toml" % (ROOT, crate), "rb"))) - allowed
    if extra: bad.append("%s depends on %s" % (crate, ", ".join(sorted(extra))))
    for f in glob.glob("%s/%s/**/*.rs" % (ROOT, crate), recursive=True):
        for n, l in enumerate(open(f), 1):
            code = re.sub(r"//.*", "", l)
            if re.search(r"\bn?vim\b|neovim", code, re.I): bad.append("%s:%d names an editor" % (f, n))
            if re.search(r"process::Command|\bCommand::new|extern \"C\"", code): bad.append("%s:%d can start a program" % (f, n))
locked = {p["name"] for p in tomllib.load(open(ROOT + "/Cargo.lock", "rb"))["package"]}
if locked & names: bad.append("Cargo.lock holds " + ", ".join(sorted(locked & names)))

ours = {os.path.basename(f)[:-3] for f in glob.glob(ROOT + "/check/*.py")}
for f in glob.glob(ROOT + "/check/*.py"):
    for node in ast.walk(ast.parse(open(f).read())):
        for m in [a.name for a in node.names] if isinstance(node, ast.Import) else [node.module] if isinstance(node, ast.ImportFrom) else []:
            if m.split(".")[0] not in sys.stdlib_module_names | ours: bad.append("%s imports %s" % (f, m))

files = [f for f in subprocess.run(["git", "-C", ROOT, "ls-files", "-z", "*.py"], capture_output=True, text=True, check=True).stdout.split("\0") if f and os.path.exists(ROOT + "/" + f)]
for f in files:
    try: compile(open(ROOT + "/" + f).read(), f, "exec")
    except SyntaxError as e: bad.append("%s:%s cannot be read: %s" % (f, e.lineno, e.msg))
if not files: bad.append("no Python file was found")
# make lint plays the example of the documentation, and cargo is green when there is none.
if "//! ```" not in open(ROOT + "/engine/src/lib.rs").read(): bad.append("no example in the documentation of the engine")

# make test looks at its own output.
# Without the flags of the make around it, or this one says with -j that it has no jobserver.
env = {k: v for k, v in os.environ.items() if k not in ("MAKEFLAGS", "MFLAGS")}
for cmd in (["make", "-C", ROOT, "help"], ["make", "-C", ROOT, "count"]):
    ran = subprocess.run(cmd, capture_output=True, env=env); out = ran.stdout
    if ran.returncode or ran.stderr: bad.append("%s ends with %d and says %r" % (" ".join(cmd), ran.returncode, ran.stderr[:200]))
    # The line itself, since a fresh seed may never print it again.
    if b"\x1b" in out: bad.append("an escape code in the output of %s: %r" % (" ".join(cmd), next(l for l in out.split(b"\n") if b"\x1b" in l)))

print("\n".join(bad) or "FORBIDDEN.md is kept, %d Python files can be read and plain output is plain" % len(files))
sys.exit(bool(bad))
