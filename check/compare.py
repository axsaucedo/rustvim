"""The engine behind PROTOCOL.md, and what counts as a difference (adrs/checks.md)."""
import hashlib, os, select, subprocess, time
from nvim import ROOT, SET, case_limit, esc, run, unhex

ENGINE = [os.environ.get("ENGINE") or ROOT + "/target/release/replay"]
LIMIT = 10


class Engine:
    """The replay program, kept for many cases. The same three calls as Nvim."""
    def __init__(self, argv=None): self.argv, self.p = argv or ENGINE, None

    def text(self, t):
        if not self.p: self.p, self.buf = subprocess.Popen(self.argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE), b""
        self.send("text " + esc(t))

    def key(self, k):
        # The text that such a line ends with is hex in the keys of a case and escaped on the wire.
        n = 3 if k.startswith("<matches ") else 2 if k.startswith("<register ") else 0
        if n: f = k[1:-1].split(" "); k = "<%s>" % " ".join(f[:n] + [esc(unhex(x)) for x in f[n:]] + [""] * (len(f) == n == 2))
        self.send(k[1:-1] if k.startswith(SET) else "key " + k)
    def send(self, line): self.p.stdin.write(line.encode("utf-8", "surrogateescape") + b"\n")

    def state(self):
        self.send("state"); self.p.stdin.flush()
        end = time.time() + LIMIT
        while not self.buf.endswith(b"end\n") or self.buf[-5:-4] not in (b"", b"\n"):
            if not select.select([self.p.stdout], [], [], max(0, end - time.time()))[0]: raise TimeoutError("the engine hangs")
            d = os.read(self.p.stdout.fileno(), 1 << 20)
            if not d: raise EOFError("the engine died")
            self.buf += d
        lines, self.buf, s = self.buf.decode("utf-8", "replace").split("\n")[:-2], b"", {}
        for l in lines:
            n = 5 if l.startswith("reg ") else 6 if l.startswith("mark ") else l.find(" ")
            s[l[:n]] = (s["host"] + "\n" if l.startswith("host ") and "host" in s else "") + l[n + 1:]  # the one name that can come twice
        return s

    def close(self):
        if not self.p: return
        self.p.kill(); self.p.wait(); self.p.stdout.close()
        try: self.p.stdin.close()  # it may still hold keys that nobody will read
        except OSError: pass
        self.p = None

    def ask(self, text, keys, walk):
        """The states, or a list with one broken state if the engine dies or hangs."""
        try:
            with case_limit("the engine"): return run(self, text, keys, walk)[0]
        except (OSError, EOFError, RuntimeError) as e:  # TimeoutError is an OSError
            self.close()
            return [{"broken": str(e) or type(e).__name__}]


def point(i, walk): return "at the end" if i == 0 else "after Esc" if i == 1 else "after u %d" % (i - 1) if i < 2 + walk[0] else "after CTRL-R %d" % (i - 1 - walk[0])


def digest(t): return "sha256 " + hashlib.sha256(t.encode("utf-8", "surrogateescape")).hexdigest()


FIRST = ("text", "mode", "pending", "cursor")


def differ(r, e):
    """The names of what differs between Neovim's state and the engine's."""
    if "broken" in e or "error" in e: return ["broken" if "broken" in e else "error"]
    if r["pending"] == "1": return [k for k in ("mode", "pending") if r.get(k) != e.get(k)]
    # Neovim shows a match while a pattern is typed, so the cursor there is its display and not its answer.
    skip = {"cursor", "want", "visual"} if r.get("cmdline", "")[:1] in ("/", "?") else set()
    # Neovim is unsteady about the jump mark when it equals the cursor.
    if any("mark '" in s and s["mark '"] == s.get("cursor") for s in (r, e)): skip.add("mark '")
    # Neovim cannot say by line where a pattern matches that may look over a line end.
    if r.get("matches") == "?": skip.add("matches")
    out = []
    for k in sorted(set(r) | set(e), key=lambda k: (k not in FIRST, k)):
        x, y = r.get(k), e.get(k)
        if k in skip or x == y or k == "message" and x and y: continue
        if x and y and x.startswith("sha256 ") and digest(y) == x: continue
        out.append(k)
    return out


def compare(ref, got):
    """The first point where the engine leaves Neovim: (point, names, Neovim's state, the engine's), or None."""
    for i, r in enumerate(ref["states"]):
        e = got[i] if i < len(got) else got[-1]
        names = differ(r, e)
        if names: return point(i, ref["walk"]), names, r, e
    return None


def show(diff):
    where, names, r, e = diff
    def val(s, k): v = s.get(k); return "nothing" if v is None else v if len(v) < 60 else v[:57] + "..."
    return "%s: %s%s" % (where, "; ".join("%s is %s, Neovim has %s" % (k, val(e, k), val(r, k)) for k in names[:3]), " and %d more" % (len(names) - 3) if len(names) > 3 else "")
