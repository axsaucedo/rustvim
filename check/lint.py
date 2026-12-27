"""Enforces FORBIDDEN.md, and that output to a pipe has no escape codes."""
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

for cmd in (["make", "-C", ROOT, "help"], ["make", "-C", ROOT, "count"], [sys.executable, ROOT + "/check/check.py", "test"]):
    out = subprocess.run(cmd, capture_output=True).stdout
    # The line itself, since a fresh seed may never print it again.
    if b"\x1b" in out: bad.append("an escape code in the output of %s: %r" % (" ".join(cmd), next(l for l in out.split(b"\n") if b"\x1b" in l)))

print("\n".join(bad) or "FORBIDDEN.md is kept and plain output is plain")
sys.exit(bool(bad))
