"""Drives the terminal program on a real pty, reads its screen as a terminal would, and looks at the bytes on disk. See tui/README.md."""
import codecs, fcntl, json, os, re, select, shutil, struct, subprocess, sys, termios, time, unicodedata
from nvim import ROOT, tokens

MODAL = ROOT + "/target/release/modal"
RECORDED = ROOT + "/recorded/tui.jsonl"
DIR = "%s/tmp/tui/%d" % (ROOT, os.getpid())
LIMIT = 20  # seconds for anything the program is waited for, long because the machine is shared
NAMED = {"<CR>": "\r", "<Esc>": "\x1b", "<BS>": "\x7f", "<Tab>": "\t", "<Space>": " ", "<lt>": "<", "<NL>": "\n", "<Up>": "\x1b[A", "<Down>": "\x1b[B",
         "<Right>": "\x1b[C", "<Left>": "\x1b[D", "<Home>": "\x1b[H", "<End>": "\x1b[F", "<Del>": "\x1b[3~", "<Insert>": "\x1b[2~"}
PLAIN = (None, None, False, False)  # letters, ground, bold, reversed
JOINS = (chr(0x200D), chr(0xFE0F))


def sent(key):
    """The bytes that a terminal sends for a key."""
    if re.fullmatch(r"<C-.>", key): return bytes([ord(key[3].upper()) & 31])
    return NAMED.get(key, key).encode()


class Term:
    """As much of a terminal as the program uses. An unknown escape code is an error, so nothing is drawn that we do not look at."""
    def __init__(self, w, h):
        self.utf8, self.rest = codecs.getincrementaldecoder("utf-8")(), ""
        self.main, self.modes, self.shape, self.clears = True, {25: True}, 0, 0
        self.resize(w, h)

    def resize(self, w, h):
        self.w, self.h, self.x, self.y, self.style = w, h, 0, 0, PLAIN
        self.cells = [[(" ", PLAIN)] * w for _ in range(h)]

    def feed(self, data):
        s = self.rest + self.utf8.decode(data); i = 0
        while i < len(s):
            if s[i] != "\x1b": self.put(s[i]); i += 1; continue
            m = re.compile(r"\x1b\[([?]?)([0-9;]*)( ?)([a-zA-Z])").match(s, i)
            if not m:
                if len(s) - i < 30: break  # the rest of it is still to come
                raise RuntimeError("unknown escape code %r" % s[i:i + 20])
            self.code(m[1], [int(n or 0) for n in m[2].split(";")], m[3] + m[4]); i = m.end()
        self.rest = s[i:]

    def code(self, private, n, what):
        if private and what in "hl":
            self.modes[n[0]] = what == "h"
            if n[0] == 1049: self.main = what == "l"
        elif what == "H": self.y, self.x = max(n[0], 1) - 1, max(n[1] if len(n) > 1 else 1, 1) - 1
        elif what == "J" and n == [2]: self.cells = [[(" ", PLAIN)] * self.w for _ in range(self.h)]; self.clears += 1
        elif what == " q": self.shape = n[0]
        elif what == "m":
            fg, bg, bold, rev = self.style
            while n:
                c = n.pop(0)
                if c == 0: fg, bg, bold, rev = PLAIN
                elif c == 1: bold = True
                elif c == 7: rev = True
                elif c in (38, 48) and n[0] == 2:
                    if c == 38: fg = tuple(n[1:4])
                    else: bg = tuple(n[1:4])
                    n = n[4:]
                else: raise RuntimeError("unknown colour %d" % c)
            self.style = fg, bg, bold, rev
        else: raise RuntimeError("unknown escape code %s%s%s" % (private, n, what))

    def put(self, c):
        if not self.main and ord(c) < 32: raise RuntimeError("a control character %r in the picture" % c)
        if self.main or not (self.y < self.h and self.x < self.w or unicodedata.combining(c)): return
        if unicodedata.combining(c) or c in JOINS:  # it joins the character before
            x = max(self.x - 1, 0)
            if self.cells[self.y][x][0] == "": x -= 1
            self.cells[self.y][x] = (self.cells[self.y][x][0] + c, self.cells[self.y][x][1]); return
        self.cells[self.y][self.x] = (c, self.style); self.x += 1
        if unicodedata.east_asian_width(c) in "WF" and self.x < self.w: self.cells[self.y][self.x] = ("", self.style); self.x += 1

    def row(self, y): return "".join(c for c, _ in self.cells[y]).rstrip()


class Modal:
    """The program on a pty. It is no controlling terminal, so the program cannot reach the one of whoever runs the checks."""
    def __init__(self, *args, size=(80, 24), env={}, argv=None):
        self.master, self.slave = os.openpty()
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", size[1], size[0], 0, 0))
        self.before, self.term, self.raw = termios.tcgetattr(self.slave), Term(*size), b""
        self.p = subprocess.Popen([argv or MODAL, *args], stdin=self.slave, stdout=self.slave, stderr=self.slave, start_new_session=True, cwd=DIR,
                                  env={"TERM": "xterm-256color", "PATH": "/nonexistent", "HOME": DIR, **env})

    def pump(self, wait):
        if not select.select([self.master], [], [], wait)[0]: return False
        data = os.read(self.master, 1 << 16); self.raw += data; self.term.feed(data); return True

    def until(self, what, limit=LIMIT):
        """Whether it comes true in time. A program that ended gets no more time than its last output takes."""
        end = time.time() + limit
        while not what():
            if time.time() > end: return False
            if not self.pump(0.05) and self.p.poll() is not None: return bool(what())
        return True

    def ready(self): return self.until(lambda: not self.term.main and self.status())

    def type(self, keys):
        """One key at a time, the next when the program has read the last. An Escape is read alone, as from a person."""
        for k in tokens(keys):
            os.write(self.master, sent(k))
            if not self.until(lambda: self.taken() or self.p.poll() is not None): raise RuntimeError("it does not read its keys")
        return self

    def taken(self): return struct.unpack("i", fcntl.ioctl(self.slave, termios.FIONREAD, b"\0" * 4))[0] == 0

    def settle(self, quiet=0.3):
        while self.pump(quiet): pass
        return self

    def status(self): return self.term.row(self.term.h - 2) if self.term.h > 1 else ""

    def message(self): return self.term.row(self.term.h - 1)

    def says(self, text): return self.until(lambda: text in self.message())

    def end(self):
        """How it ended: the exit code, and None if it had to be stopped."""
        self.until(lambda: self.p.poll() is not None)
        code = self.p.poll()
        if code is None: self.p.kill(); self.p.wait()
        while self.pump(0): pass
        self.after = termios.tcgetattr(self.slave)
        os.close(self.master); os.close(self.slave)
        return code

    def put_back(self): return self.term.main and self.term.modes[25] and self.term.shape == 0 and self.term.style == PLAIN and self.after == self.before


def path(name, data=None):
    p = DIR + "/" + name
    if data is not None:
        with open(p, "wb") as f: f.write(data)
    return p


def read(p):
    with open(p, "rb") as f: return f.read()


# --- the bytes on disk, beside Neovim's ---
BOM = chr(0xFEFF)
EDGES = [("no final newline", "one\ntwo", "x"), ("an empty file", "", "ihello<Esc>"), ("a new file", None, "ia<CR>b<Esc>"), ("an empty file, saved as it is", "", ""),
         ("one empty line", "\n", ""), ("an indented first line", "\t  indented\n", "iX<Esc>"), ("all lines deleted", "a\nb\n", "dG"), ("a line typed after that", "a\n", "ddix<Esc>"),
         ("CRLF", "a b\r\nc\r\n", "wx.ox<CR>y<Esc>"), ("CRLF without a final newline", "ab\r\ncd", "x"), ("CR at the very end", "ab\r\ncd\r", "x"), ("both kinds of line end", "ab\r\ncd\nef\r\n", "jx"),
         ("CR alone", "ab\rcd\n", "x"), ("one CRLF", "\r\n", "ix<Esc>"), ("CRLF, all deleted", "a\r\n", "dd"), ("a CR typed in", "ab\n", "i<C-v><CR><Esc>"),
         ("a byte order mark", BOM + "héllo\n", "x"), ("a byte order mark alone", BOM, "ia<Esc>"), ("a byte order mark and all deleted", BOM + "a\n", "dd"), ("a byte order mark and CRLF", BOM + "a\r\nb\r\n", "Ax<Esc>"),
         ("tabs, wide and combining characters", "\tfoo 日本語 bar\ne%sa%sx\n" % (chr(0x301), chr(0x308)), "wwix<Esc>jlx$aü<Tab>é<Esc>j"), ("tabs in the middle", "a\tb\tc\n", "f<Tab>;ix<Esc>l"),
         ("control characters", "a\x01b\x7f\x85c\x00d\n", "lx$"), ("undone again", "ab\ncd\n", "xjddu"), ("a long line", "word " * 60 + "\n", "$bix<Esc>0fo")]


def cases():
    """Real sessions on real files, and the kinds of file that a save can get wrong."""
    import check
    whole = {}
    for c in check.sessions([2, 3, 4]): whole[c["id"].split(",")[0]] = c
    for name, c in whole.items(): yield "session " + name, c["text"], c["keys"]
    yield from EDGES


def record():
    """What Neovim leaves on disk for the same keys, and where its cursor stands at the start and before the save."""
    import nvim
    ed, lines = nvim.Nvim(fresh=True), []
    where = lambda: "%d:%d" % tuple(ed.lua("return {vim.fn.line('.'), vim.fn.virtcol('.')}"))
    for name, text, keys in cases():
        ed.start(); f = ed.dir + "/real"
        if os.path.exists(f): os.unlink(f)
        if text is not None:
            with open(f, "wb") as out: out.write(text.encode())
        ed.call("nvim_command", "silent edit real"); first = where()
        for k in tokens(keys): ed.key(k)
        last = where()
        for k in tokens(":w<CR>"): ed.key(k)
        lines.append(json.dumps({"id": name, "text": text, "keys": keys, "first": first, "last": last, "saved": read(f).decode()}, ensure_ascii=False))
    ed.close()
    with open(RECORDED, "w") as f: f.write("\n".join(lines) + "\n")
    print("recorded/tui.jsonl: %d files that Neovim saved" % len(lines))


def beside_neovim():
    for line in open(RECORDED):
        c = json.loads(line); f = path("real", None if c["text"] is None else c["text"].encode())
        if c["text"] is None and os.path.exists(f): os.unlink(f)
        m = Modal(f); m.ready()
        first = m.until(lambda: c["first"] in m.status().split())
        last = m.type(c["keys"]).until(lambda: c["last"] in m.status().split())
        m.type(":w<CR>"); m.says("saved"); m.type(":q<CR>")
        code, got = m.end(), read(f) if os.path.exists(f) else None
        yield "%s: the bytes on disk" % c["id"], got == c["saved"].encode() and code == 0
        yield "%s: the cursor at the start and at the end, %s and %s" % (c["id"], c["first"], c["last"]), first and last


# --- our own rules, from tui/README.md ---
def opening():
    def plain(*args):  # no terminal
        r = subprocess.run([MODAL, *args], capture_output=True, stdin=subprocess.DEVNULL, cwd=DIR, timeout=LIMIT)
        return r.returncode, r.stdout + r.stderr
    good, bad = path("good", b"text\n"), path("bad", b"caf\xe9\n")
    for what, args, want in (("--help", ["--help"], 0), ("no file", [], 2), ("two files", [good, good], 2), ("no terminal", [good], 2)):
        code, out = plain(*args)
        yield "%s prints one plain line and ends with %d" % (what, want), code == want and out.count(b"\n") == 1 and b"\x1b" not in out
    os.makedirs(DIR + "/folder", exist_ok=True)
    locked = path("locked", b"x\n"); os.chmod(locked, 0)
    for what, f in (("not UTF-8", bad), ("a folder", DIR + "/folder"), ("a file that may not be read", locked)):
        m = Modal(f); code = m.end()
        yield "%s is refused with 1 before the screen changes" % what, code == 1 and b"\x1b" not in m.raw and m.raw.count(b"\n") == 1
    os.chmod(locked, 0o600)
    yield "a file that is not UTF-8 is left alone", read(bad) == b"caf\xe9\n"


RULES = [opening]


def results():
    """For make test: the checks under their source of truth, as check.py wants them."""
    os.makedirs(DIR, exist_ok=True)
    def ask(kind, group):
        try: return [(5, None if ok else "terminal, %s: %s" % (kind, what)) for what, ok in group()]
        except Exception as e: return [(5, "terminal, %s: %s: %s: %s" % (kind, group.__name__, type(e).__name__, e))]
    only = os.environ.get("ONLY", "")
    out = [("Neovim, recorded: terminal", ask("beside Neovim", beside_neovim) if only in "beside_neovim" else []),
           ("our own rule: terminal", [r for g in RULES if only in g.__name__ for r in ask("our rule", g)])]
    shutil.rmtree(DIR)
    return out


if __name__ == "__main__":
    if sys.argv[1:] == ["record"]: record(); sys.exit()
    bad = 0
    for name, rs in results():
        fails = [m for _, m in rs if m]; bad += len(fails)
        print("\n".join(["FAILS  " + m for m in fails] + ["%-30s %7d %7d" % (name, len(rs), len(rs) - len(fails))]))
    sys.exit(bool(bad))
