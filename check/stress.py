"""Random keys typed into a debug build of the engine, which must never panic, take long, take much memory or get stuck. Only our own rule."""
import multiprocessing, os, random, re, select, signal, subprocess, sys, tempfile, time
import patterns
from compare import ROOT, Engine
from nvim import HERE, esc, tokens

DEBUG = ROOT + "/target/debug/replay"
SECONDS, BYTES = 2, 1 << 30  # processor time for one key, and memory for one case
JOBS = int(os.environ.get("JOBS", 2))  # the machine is shared

ACUTE, JOINER = chr(0x301), chr(0x200D)
NAMES = [k for k in dict.fromkeys(re.findall("<[A-Z][^>]*>", open(HERE + "/PROTOCOL.md").read())) if k != "<C-x>"] + ["<C-%s>" % chr(c) for c in range(97, 123)]
CHARS = [chr(c) for c in range(33, 127) if chr(c) != "<"] + ["<lt>", " ", "é", "漢", "🙂", ACUTE, "\x1b", "\x01"]
COUNTS = ["2", "3", "7", "40", "3000", "99999", "99999999", "4294967296", "18446744073709551616"]
WHOLE = ["<Esc>", "<Esc>", "dd", "yy", "p", "P", "x", ".", ".", "u", "<C-r>", "iab<Esc>", "A<CR>x<Esc>", "R漢<Esc>", "v", "V", "<C-v>", "j", "w", "$", "G", "gg", "gv", "gi", "J", ">>", "yG", "dG", "<C-r>\"", "qa", "q", "@a",
         "diw", "va(", "yap", "cit", "I", "A", "c", "d", "o", ":s/a/b/g<CR>", ":%s/\\(a*\\)*b//<CR>", "/a<CR>", "n"]

LONG = "".join("line %d (of) \t漢 e%s.\n" % (i, ACUTE) for i in range(100000))
ODD = ["", "\n", "\n\n", "a", "aaa\n", "e%sx%s\n" % (ACUTE, ACUTE), ACUTE + "\n", "漢字 漢\n\tx\n", "\t\t漢\n a\tb\n\n   \n", "a\x01b\x7f\x1b\x00c\r\n", "(a [b {c} \"d\"] <b>e</b>)\n\n.  x. y\n", "👩%s👩%s👧 né\n" % (JOINER, JOINER),
       "x" * 30000 + "\n", "( \" ' \\" * 3000, LONG, "\n" * 100000]

# What a review of phase 2 found: text, keys, and the text that must be left, or None if any will do.
FOUND = [("aaa\n", "A<Esc>03régix", None), ("ab\ncd\n", "d<Insert>", "ab\ncd\n"), ("ab\n", "r<C-v>010", "\0b\n"), ("ab\n", "r<C-v>x0a", "\0b\n"), ("ab\n", "x\x1bx", "\n"),
         ("e%se%s\n" % (ACUTE, ACUTE), "3rx", "e%se%s\n" % (ACUTE, ACUTE)), ("a\n", "R<C-d>z<Esc>51694.", None), ("a\n", "99999999R<C-t>a<Esc>", None), ("x" * 20 + "\n", "y$99999999p", None), ("\n", "ix<Esc>99999999\".p", None),
         ("\n", "99999999ix<Esc><Esc><Esc>", None), (LONG, "dG", ""), (LONG, "yG99999999P", LONG), (LONG, "v99999jdu", LONG),
         ("a" * 40 + "\n", r"/\(a*\)*b<CR>", "a" * 40 + "\n"), ("a" * 40 + "\n", r":s/\(a*\)*b/x/<CR>", "a" * 40 + "\n"), ("a" * 40 + "\n", r"/\(\(a*\)*\1\)*b<CR>", "a" * 40 + "\n"), ("x" * 30000 + "\n", r"/x\+y<CR>", None),
         (LONG, r"/\_.*zz<CR>", LONG), (LONG, r":%s/\w\+/[&]/g<CR>", None), (LONG, r":%s/$/\r/<CR>", None), (LONG, r":%s/\n//<CR>", None), ("a" * 3000 + "\n", ":s/a/&&&&&&&&/g<CR>g&g&g&g&g&", None), ("a\n", "/" + r"\(" * 3000 + "<CR>", "a\n"),
         ("a\n", ":s/a/~~/<CR>" + "g&" * 60, None), ("aaa\n", r"/\(\(\(a\{99}\)\{99}\)\{99}\)\{99}<CR>", "aaa\n"), ("\n" * 100000, "51616I<CR><Esc>", None), ("\n" * 9, r":s/\n\{}/<CR>", "\n"), ("abc\n", "2ld:s/b/é/<CR>", None), ("\n" * 100000, r":%s/[a\n]/~~/g<CR>", None), ("x" * 30000 + "\n", r"/\(x*\)\1y<CR>", None), ("\n" * 100000, r":s/\_[ab]\+/&&/g<CR>", "\n" * 200001), ("<g\n" * 1500, "Gcit", None), ("<g\n" * 1500 + "></g>", "Gcit", None), ("\ta漢\nx\n", "yyj]p", "\ta漢\nx\na漢\n"),
         ('. "a\n', "4294967296(", '. "a\n'), ("aaa\n", r"/\(a\)\{99999999999999999999}<CR>", "aaa\n"), ("\n" * 4000, r":s/\(\|\_.*\)\{2}\1b/x/<CR>", "\n" * 4000)]


class Watched(Engine):
    """The engine with a limit on processor time and memory for each key. Time on the clock says little on a busy machine."""
    def __init__(self): super().__init__([DEBUG]); self.err = tempfile.TemporaryFile()

    def text(self, t):
        self.p, self.buf = subprocess.Popen(self.argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.err), b""
        self.send("text " + esc(t)); self.wait()

    def key(self, k): super().key(k); self.wait()

    def usage(self):
        f = subprocess.run(["/bin/ps", "-o", "time=,rss=", "-p", str(self.p.pid)], capture_output=True, text=True).stdout.split()
        if len(f) < 2: return 0, 0
        m, s = f[0].rsplit(":", 1)
        return int(m.split(":")[-1]) * 60 + float(s), int(f[1]) * 1024

    def wait(self):
        """An unknown line is answered at once, so the answer to an empty one says that the key is done."""
        self.send(""); self.p.stdin.flush()
        first, end = None, time.time() + 120
        while not select.select([self.p.stdout], [], [], 0.1)[0]:
            used, held = self.usage()
            first = used if first is None else first
            if used - first > SECONDS or time.time() > end: raise RuntimeError("one key takes more than %d s" % SECONDS)
            if held > BYTES: raise RuntimeError("more than %d MB" % (BYTES >> 20))
        if not os.read(self.p.stdout.fileno(), 1 << 16): raise EOFError

    def look(self, most=1 << 25):
        """(mode, the start of the text). The whole state may be larger than this program should hold."""
        self.send("state"); self.p.stdin.flush()
        text, last, mode, end = b"", b"", None, time.time() + 120
        while not last.endswith(b"\nend\n"):
            if not select.select([self.p.stdout], [], [], max(0, end - time.time()))[0]: raise RuntimeError("the state takes too long")
            d = os.read(self.p.stdout.fileno(), 1 << 20)
            if not d: raise EOFError
            last = last[-100:] + d
            if len(text) < most: text += d
            mode = mode or re.search(rb"\nmode (\S+)\n", last)
        return mode[1].decode(), text[5:].split(b"\n", 1)[0].decode("utf-8", "replace")

    def finish(self):
        """Ends the process and says how much memory it had at most."""
        try: self.p.stdin.close()
        except OSError: pass
        self.p.stdout.close()
        _, status, used = os.wait4(self.p.pid, 0)
        self.p.returncode, self.p = status, None
        return used.ru_maxrss


def look(r):
    """A search or a substitute with a random pattern, of which some are wrong or out of the list."""
    p = patterns.keys(patterns.branches(r, 2, [0, []]) + r.choice([""] * 6 + [r"\(", r"\{", "[", "\\", r"\@<=", "*", "~~~"]))
    if r.random() < 0.5: return r.choice("/?") + p + r.choice(["", "", "/e+2", "?b-99999999", "/+3", "/;/a", "/99999999999999999999"]) + "<CR>" + r.choice(["", "n", "N", "3n", "99999999n"])
    return ":" + r.choice(["", "%", "1,", "$", "2;+1", ".,.+99999", "/a/,", "99999999999999999999"]) + "s/" + p + r.choice(["/", "/&&/g", r"/\r/g", r"/\U\1&~/g", "/~~/g", "/x/gi 3", "/x/n"]) + "<CR>" + r.choice(["", "&", "g&", "u", "g&g&g&"])


def fails(text, keys, want=None):
    """What goes wrong, or None."""
    e, done = Watched(), 0
    try:
        e.text(text)
        for k in tokens(keys) + ["<Esc>"] * 3: e.key(k); done += 1
        mode, left = e.look()
        if e.finish() > BYTES: return "more than %d MB" % (BYTES >> 20)
        if mode != "n": return "three Escapes leave it in mode " + mode
        if want is not None and left != esc(want): return "the text is %s and not %s" % (left[:80], esc(want)[:80])
    except (OSError, EOFError, RuntimeError) as x:
        if e.p: os.kill(e.p.pid, signal.SIGKILL); e.finish()  # Popen.kill would take the exit away from wait4
        e.err.seek(0)
        return (e.err.read().decode("utf-8", "replace").strip().replace("\n", " ")[:300] or str(x) or "it died") + " at key %d" % (done + 1)


def case(seed, i):
    r = random.Random("%s/%d" % (seed, i))
    text = r.choice(ODD) if r.random() < 0.7 else "".join(r.choice(["a", "b ", "\t", "漢", ACUTE, "\n", "(", ")", '"', "<b>", "</b>", ". ", "\x02", "é"]) for _ in range(r.randint(1, 60)))
    return text, "".join(look(r) if r.random() < 0.15 else r.choice(r.choice([WHOLE, WHOLE, WHOLE, CHARS, NAMES, COUNTS])) for _ in range(r.randint(3, 40)))


def worker(a):
    seed, first, end, count = a
    done, bad = 0, []
    for i in range(first, 1 << 40, JOBS):
        if time.time() > end or count and done >= count or len(bad) == 5: break
        done += 1
        why = fails(*case(seed, i))
        if why: bad.append((i, why))
    return done, bad


def shorter(text, keys):
    """The keys that are left when no part of them can go without the failure, as far as a minute allows."""
    ks, end = tokens(keys), time.time() + 60; size = max(1, len(ks) // 2)
    while size:
        i = 0
        while i < len(ks) and time.time() < end:
            if fails(text, "".join(ks[:i] + ks[i + size:])): ks = ks[:i] + ks[i + size:]
            else: i += size
        size //= 2
    return text, "".join(ks)


def known():
    return ["found before: text %s keys %s: %s" % (esc(t[:60]), k, w) if w else None for t, k, want in FOUND for w in [fails(t, k, want)]]


def fresh(seconds, count=0, shorten=False):
    """(seed, how many cases ran, what failed). count is for each job."""
    seed = os.environ.get("SEED") or "%08x" % random.SystemRandom().getrandbits(32)
    with multiprocessing.Pool(JOBS) as pool: res = pool.map(worker, [(seed, j, time.time() + seconds, count) for j in range(JOBS)], 1)
    bad = []
    for i, why in [b for _, bs in res for b in bs]:
        text, keys = shorter(*case(seed, i)) if shorten else case(seed, i)
        bad.append("stress seed %s case %d: text %s keys %s: %s" % (seed, i, esc(text[:200]), esc(keys), fails(text, keys) or why))
    return seed, sum(n for n, _ in res), bad


if __name__ == "__main__":
    old = [m for m in known() if m]
    seed, n, bad = fresh(float(sys.argv[1]), shorten=True)
    print("\n".join(old + bad))
    print("seed %s: %d fresh cases, %d fail. Of %d found before, %d fail." % (seed, n, len(bad), len(FOUND), len(old)))
    sys.exit(bool(old or bad or not n))
