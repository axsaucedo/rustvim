"""Drives the terminal program on a real pty, reads its screen as a terminal would, and looks at the bytes on disk. See adrs/terminal.md."""
import atexit, codecs, fcntl, json, os, re, resource, select, shutil, signal, stat, struct, subprocess, sys, termios, time, unicodedata
from nvim import ROOT, tokens

MODAL = ROOT + "/target/release/rustvim"
PANICS = ROOT + "/target/release/examples/panics"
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
                if len(s) - i < 60: break  # the rest of it is still to come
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
    started = []

    def __init__(self, *args, size=(80, 24), env={}, argv=None, first=None):
        self.master, self.slave = os.openpty()
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", size[1], size[0], 0, 0))
        self.before, self.term, self.raw = termios.tcgetattr(self.slave), Term(*size), b""
        self.p = subprocess.Popen([argv or MODAL, *args], stdin=self.slave, stdout=self.slave, stderr=self.slave, start_new_session=True, cwd=DIR, preexec_fn=first,
                                  env={"TERM": "xterm-256color", "PATH": "/nonexistent", "HOME": DIR, **env})
        self.started.append(self.p)

    def pump(self, wait):
        if not select.select([self.master], [], [], wait)[0]: return False
        data = os.read(self.master, 1 << 16); self.raw += data; self.term.feed(data); return True

    def until(self, what, limit=LIMIT):
        """Whether it comes true in time. A program that ended gets no more time than its last output takes."""
        end = time.time() + limit
        while not what():
            if time.time() > end: return False
            if not self.pump(0.005) and self.p.poll() is not None: return bool(what())
        return True

    def resize(self, *size):
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", size[1], size[0], 0, 0)); self.term.resize(*size)
        self.p.send_signal(signal.SIGWINCH)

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
        self.after[3] &= ~0x20000000  # PENDIN, which the kernel sets by itself for keys that came before
        os.close(self.master); os.close(self.slave)
        return code

    def put_back(self): return self.term.main and self.term.modes[25] and self.term.shape == 0 and self.term.style == PLAIN and self.after == self.before


@atexit.register
def stop_all():
    """However a script ends, no program that it started runs on."""
    for p in Modal.started:
        if p.poll() is None: p.kill(); p.wait()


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
         ("control characters", "a\x01b\x7f\x85c\x00d\n", "lx$"), ("undone again", "ab\ncd\n", "xjddu"), ("a long line", "word " * 60 + "\n", "$bix<Esc>0fo"),
         ("a pasted macro, which has bytes that are not UTF-8", "a bcb\nx\n", "qafbxqjo<Esc>\"ap$"), ("such bytes in a block", "a bcb\nxy\nz\n", "qafbxqj\"apyyjVp0l<C-v>jd$")]


def cases():
    """Real sessions on real files, and the kinds of file that a save can get wrong."""
    import check
    whole = {}
    for c in check.sessions([2, 3, 4]): whole[c["id"].split(",")[0]] = c
    for name, c in whole.items(): yield "session " + name, c["text"], c["keys"] + "<Esc>"  # some end while typing
    yield from EDGES


def record():
    """What Neovim leaves on disk for the same keys, and where its cursor stands at the start and before the save."""
    import nvim
    ed, lines = nvim.Nvim(fresh=True), []
    # Where the cursor is drawn. virtcol() would be the end of a wide character.
    where = lambda: "%d:%d" % tuple(ed.lua("vim.wo.wrap = false vim.cmd('redraw') local r = {vim.fn.line('.'), vim.fn.wincol() + vim.fn.winsaveview().leftcol} vim.wo.wrap = true return r"))
    for name, text, keys in cases():
        ed.start(); f = ed.dir + "/real"
        if os.path.exists(f): os.unlink(f)
        if text is not None:
            with open(f, "wb") as out: out.write(text.encode())
        ed.call("nvim_command", "silent edit real"); first = where()
        for k in tokens(keys): ed.key(k)
        last = where()
        for k in tokens(":w<CR>"): ed.key(k)
        # A byte that is not UTF-8 is a lone surrogate here, which only fits into the file as an escape.
        lines.append(json.dumps({"id": name, "text": text, "keys": keys, "first": first, "last": last, "saved": read(f).decode("utf-8", "surrogateescape")}, ensure_ascii=False))
    ed.close()
    lines = [re.sub("[%s-%s]" % (chr(0xDC80), chr(0xDCFF)), lambda m: chr(92) + "u%04x" % ord(m[0]), l) for l in lines]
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
        yield "%s: the bytes on disk" % c["id"], got == c["saved"].encode("utf-8", "surrogateescape") and code == 0
        yield "%s: the cursor at the start and at the end, %s and %s" % (c["id"], c["first"], c["last"]), first and last


# --- our own rules, from adrs/terminal.md ---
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
    os.makedirs(DIR + "/shut", exist_ok=True); inside = path("shut/inside", b"x\n"); os.chmod(DIR + "/shut", 0); m = Modal(inside); code = m.end(); os.chmod(DIR + "/shut", 0o700)
    yield "so is one in a folder that may not be read, which does not open as a new file", code == 1 and b"\x1b" not in m.raw and m.raw.count(b"\n") == 1
    yield "a file that is not UTF-8 is left alone", read(bad) == b"caf\xe9\n"


def leaving():
    f = path("leave", b"one\ntwo")  # without a final newline, so that a save shows
    def after(keys): m = Modal(f); m.ready(); m.type(keys); return m.end(), m
    code, m = after(":q<CR>")
    yield ":q ends with 0 and puts the terminal back", code == 0 and m.put_back()
    yield "a missing final newline alone is no change, for :q and for :x", read(f) == b"one\ntwo" and after(":x<CR>")[0] == 0 and read(f) == b"one\ntwo"
    m = Modal(f); m.ready(); m.type("x:q<CR>")
    yield ":q with changes refuses and says so", m.says("not saved") and m.p.poll() is None
    m.type("u:q<CR>")
    yield "undoing back to what is on disk is clean again", m.end() == 0
    code, m = after("x:q!<CR>")
    yield ":q! drops the changes", code == 0 and m.put_back() and read(f) == b"one\ntwo"
    yield ":x saves what changed", after("x:x<CR>")[0] == 0 and read(f) == b"ne\ntwo\n"
    path("leave", b"one")
    yield ":wq always writes", after(":wq<CR>")[0] == 0 and read(f) == b"one\n"
    for name in ("SIGTERM", "SIGHUP"):
        path("leave", b"one\n"); m = Modal(f); m.ready(); m.type("xi"); m.p.send_signal(getattr(signal, name)); code = m.end()
        yield name + " puts the terminal back, saves nothing and ends with 0", code == 0 and m.put_back() and read(f) == b"one\n"
    # Without a controlling terminal no signal says that the terminal is gone.
    m = Modal(f); m.ready(); os.close(m.master); os.close(m.slave)
    yield "it ends with 0 when its terminal goes away", m.p.wait(LIMIT) == 0
    # The program has no known way to panic from outside, so an example that uses its screen does. A hidden switch in the program would be worse.
    m = Modal(argv=PANICS); code = m.end()
    yield "a panic puts the terminal back and then says what happened", code == 101 and m.put_back() and m.raw.rfind(b"on purpose") > m.raw.rfind(b"\x1b[?1049l") > 0


def saving():
    f = path("save", b"one\n"); m = Modal(f); m.ready()
    path("save", b"other\n"); m.type("x:w<CR>")
    yield ":w refuses when the file changed on disk", m.says("changed on disk") and read(f) == b"other\n"
    m.type(":wq<CR>"); refused = m.says("changed on disk")
    yield ":wq does not leave then", refused and m.p.poll() is None
    yield "nor does :x, and it writes over nothing", m.type(":x<CR>").settle().p.poll() is None and read(f) == b"other\n"
    m.type(":w!<CR>")
    yield ":w! writes over it", m.says("saved") and read(f) == b"ne\n"
    os.chmod(f, 0o444); m.type("x:w!<CR>")
    yield "a file without write permission is refused, and the text stays", m.says("not saved") and read(f) == b"ne\n" and "e" == m.term.row(0)
    os.chmod(f, 0o750); os.link(f, path("hard")); os.symlink(f, path("soft"))
    m.type(":w<CR>"); m.says("saved, ")
    yield "a save keeps the permissions and the hard link", stat.S_IMODE(os.stat(f).st_mode) == 0o750 and read(path("hard")) == b"e\n"
    m.type(":q<CR>"); m.end()
    m = Modal(path("soft")); m.ready(); m.type("ix<Esc>:wq<CR>"); m.end()
    yield "a save through a link keeps the link", os.path.islink(path("soft")) and read(f) == b"xe\n"
    new = path("new"); m = Modal(new); m.ready(); path("new", b"somebody's\n"); m.type("ix<Esc>:w<CR>")
    yield "a new file that somebody else made is not lost", m.says("changed on disk") and read(new) == b"somebody's\n"
    m.type(":q!<CR>"); m.end()
    new = path("newer"); m = Modal(new); m.ready(); path("newer", b"somebody's\n"); os.chmod(new, 0o200); m.type("ix<Esc>:w<CR>")
    refused = m.says("changed on disk"); os.chmod(new, 0o600)
    yield "nor one that cannot be read", refused and read(new) == b"somebody's\n"
    m.type(":q!<CR>"); m.end()
    m = Modal(path("no/such/folder")); m.ready(); m.type("ix<Esc>:wq<CR>")
    yield "a save that fails says why and does not leave", m.says("not saved") and m.p.poll() is None
    m.type(":s/x/y/<CR>:foo<CR>")
    yield "an unknown line is an error", m.says("foo") and m.term.row(0) == "y"
    m.type(":q!<CR>"); m.end()
    f = path("same", b"one\n"); m = Modal(f); m.ready(); m.type("rx:q<CR>")
    yield "a change that leaves the length as it is counts as one", m.says("not saved, :w saves") and m.p.poll() is None
    path("same", b"two\n"); m.type(":w<CR>")
    yield "also when somebody else made it", m.says("changed on disk") and read(f) == b"two\n"
    m.type(":q!<CR>"); m.end()
    f = path("gone", b"one\n"); m = Modal(f); m.ready(); m.type("x:w other<CR>")
    yield ":w with a name behind it is refused, and saves nothing", m.says("no such command") and read(f) == b"one\n" and not os.path.exists(path("other"))
    os.remove(f); m.type(":w<CR>")
    yield "a file that somebody has deleted is made again, with the whole text", m.says("saved, 3 bytes") and read(f) == b"ne\n"
    os.write(m.master, b"ix\x1b:wq\r")
    yield "keys that come together with an Escape are commands and no text", m.end() == 0 and read(f) == b"xne\n"
    # A limit on the size of a file stands in for a full disk: it stops the write in the middle, too.
    def full(): signal.signal(signal.SIGXFSZ, signal.SIG_IGN); resource.setrlimit(resource.RLIMIT_FSIZE, (4000, 4000))
    old = b"one\n" * 500; f = path("full", old); m = Modal(f, first=full); m.ready(); m.type("yyG2000p:w<CR>")
    yield "a save that the disk has no room for leaves the file as it was", m.says("not saved") and read(f) == old
    m.type("uix<Esc>:w<CR>")
    yield "and the next one that fits is taken", m.says("saved, ") and len(read(f)) == len(old) + 1
    m.type(":q!<CR>"); m.end()
    f = path("fullnew"); m = Modal(f, first=full); m.ready(); m.type("ione<Esc>yy2000p:w<CR>")
    yield "and it leaves no half of a new file", m.says("not saved") and not os.path.exists(f)
    m.type(":q!<CR>"); m.end()
    f = path("behind"); os.symlink(f, path("ahead")); m = Modal(path("ahead"), first=full); m.ready(); m.type("ione<Esc>yy2000p:w<CR>")
    yield "nor behind a link, which stays", m.says("not saved") and os.path.islink(path("ahead")) and not os.path.exists(f)
    m.type(":q!<CR>"); m.end()
    f = path("cut", b"one\n" * 1500); m = Modal(f, first=full); m.ready(); m.type("ix<Esc>:w<CR>")
    yield "it says so when the old text has no room either", m.says("cut short") and len(read(f)) == 4000
    m.type("u:q<CR>"); yield "the text then counts as unsaved, also after an undo", m.says("not saved, :w saves") and m.p.poll() is None
    m.type(":w<CR>"); yield "the next :w that fails says again that the file is cut short", m.says("cut short") and len(read(f)) == 4000
    m.type("1000dd:w<CR>"); yield "and :w saves it once there is room", m.says("saved, 2000 bytes") and read(f) == b"one\n" * 500
    m.type(":q!<CR>"); m.end()
    f = path("narrow", b"one\n" * 1500); m = Modal(f, size=(60, 24), first=full); m.ready(); m.type("ix<Esc>:w<CR>")
    yield "in a window of 60 columns too", m.until(lambda: m.message().startswith("not saved") and "cut short" in m.message())
    m.type(":q!<CR>"); m.end()
    f = path("repaired", b"one\n" * 1500); m = Modal(f, first=full); m.ready(); m.type("ix<Esc>:w<CR>"); m.says("cut short")
    plain = lambda: m.until(lambda: "not saved: " in m.message() and "cut short" not in m.message())
    path("repaired", b"theirs\n"); m.type(":w!<CR>"); kept = plain() and read(f) == b"theirs\n"; m.type(":w<CR>")
    yield "a cut file that somebody has repaired is theirs, and :w asks", kept and m.says("changed on disk") and read(f) == b"theirs\n"
    os.remove(f); m.type(":w<CR>"); yield "and one that they have deleted is not said to be cut short", plain() and not os.path.exists(f)
    m.type(":q!<CR>"); m.end()
    f = path("unread", b"one\n"); m = Modal(f, first=full); m.ready(); os.chmod(f, 0o200); m.type("yy2000p:w!<CR>")
    yield "and when the old text could not be read", m.says("cut short") and m.type(":q!<CR>") and m.end() == 0
    # Without room for 1 byte the system ends the program at its first write, so where a kill would hurt most is no matter of luck.
    def killed(): signal.signal(signal.SIGXFSZ, signal.SIG_DFL); resource.setrlimit(resource.RLIMIT_CORE, (0, 0)); resource.setrlimit(resource.RLIMIT_FSIZE, (0, 0))
    f = path("killed", old); m = Modal(f, first=killed); m.ready(); m.type("x:w<CR>")
    yield "a program that is killed as it begins to save leaves the file as it was", m.end() == -signal.SIGXFSZ and read(f) == old


def kept():
    folder = DIR + "/.local/state/rustvim"
    def words(name):
        try: return sorted(read(folder + "/" + n) for n in os.listdir(folder) if n.startswith(name + ".") and not n.endswith(".new"))
        except FileNotFoundError: return []  # no folder yet, or a file that went while we looked
    def start(name, data=None, **more): m = Modal(path(name, data), **more); m.ready(); return m
    def killed(m): m.p.kill(); m.end()
    def quiet(m): m.settle(); return m.message() == ""
    def leave(m): m.type(":q!<CR>"); return m.end()

    m = start("closed", b"one\n"); m.type("ihello <Esc>"); os.close(m.master); os.close(m.slave); m.p.wait(LIMIT)
    yield "a terminal that goes away leaves the page as it was and the words beside it", read(path("closed")) == b"one\n" and words("closed") == [b"hello one\n"]
    modes = [stat.S_IMODE(os.stat(p).st_mode) for p in [folder] + [folder + "/" + n for n in os.listdir(folder)]] if words("closed") else []
    yield "which nobody else can read", modes[:1] == [0o700] and set(modes[1:]) == {0o600}
    m = start("closed"); yield "the page opens as it is on disk and says that there are words", m.says(":recover shows unsaved words from ") and m.says(":forget") and m.term.row(0) == "one" and "[+]" not in m.status()
    m.type(":q<CR>"); m.end(); m = start("closed"); yield "and says so each time, since looking is no answer", m.says(":recover")
    m.type("x:recover<CR>"); yield ":recover refuses while there are other changes", m.says("not saved") and m.term.row(0) == "ne"
    m.type("u:recover<CR>"); yield ":recover shows the words and saves nothing", m.until(lambda: m.term.row(0) == "hello one" and "[+]" in m.status()) and read(path("closed")) == b"one\n"
    m.type(":q<CR>"); yield "so :q refuses", m.says("not saved") and m.p.poll() is None
    leave(m); yield "and after :q! the words are still there", words("closed") == [b"hello one\n"]
    m = start("closed"); m.type(":recover<CR>:w<CR>"); m.says("saved, "); m.type(":q<CR>"); m.end()
    yield ":w saves them, and then no second copy stays", read(path("closed")) == b"hello one\n" and words("closed") == []
    m = start("closed"); yield "and nothing is said", quiet(m); leave(m)

    for name in ("SIGHUP", "SIGTERM"):
        m = start(name, b"one\n"); m.type("iab"); m.type("c"); m.p.send_signal(getattr(signal, name)); code = m.end()
        yield name + " right after a key keeps that key too", code == 0 and m.put_back() and words(name) == [b"abcone\n"]
    m = start("killed", b"one\n"); m.type("ia"); first = m.until(lambda: words("killed") == [b"aone\n"], 3); m.type("b")
    yield "a kill loses no more than the last second", first and m.until(lambda: words("killed") == [b"abone\n"], 3); killed(m)
    m = start("killed"); m.type(":recover<CR>"); yield "and the words come back", m.until(lambda: m.term.row(0) == "abone")
    m.type(":forget<CR>"); yield ":forget deletes them and leaves the page and the screen alone", m.says("deleted") and m.term.row(0) == "abone" and read(path("killed")) == b"one\n"
    leave(m); m = start("killed"); yield "and they are not asked about again", quiet(m) and words("killed") == []
    m.type(":recover<CR>"); yield ":recover without words is an error", m.says("no unsaved words"); m.type(":forget<CR>"); yield "and :forget too", m.says("no unsaved words"); leave(m)
    m = start("killed"); m.type("ix<Esc>"); m.until(lambda: words("killed")); killed(m); m = start("killed"); m.type(":forget<CR>")
    yield "one text can be forgotten unseen", m.until(lambda: words("killed") == [], 3); leave(m)
    m = start("never"); m.type("ia<CR>b"); m.until(lambda: words("never") == [b"a\nb\n"]); killed(m); m = start("never"); m.type(":recover<CR>:w<CR>")
    yield "a page that was never saved", m.says("saved, 4 bytes") and read(path("never")) == b"a\nb\n"; leave(m)

    for what, keys in ((":q!", "x:q!<CR>"), (":wq", "x:wq<CR>"), ("undoing them and :q", "xu:q<CR>")):
        m = start("ended", b"one\n"); m.type(keys[0]); there = m.until(lambda: words("ended")); m.type(keys[1:]); m.end()
        yield "after %s nothing is kept" % what, there and words("ended") == []
    m = start("saved", b"one\n"); m.type("x"); m.until(lambda: words("saved")); killed(m); path("saved", b"ne\n"); m = start("saved")
    yield "words that are in the page already are not kept twice", quiet(m) and words("saved") == []; leave(m)
    m = start("more", b"one\n"); m.type("x"); m.until(lambda: words("more")); killed(m); m = start("more"); m.type(":recover<CR>ab<Esc>:w<CR>")
    yield "words that were changed before the save stay, and it says so", m.says(":forget") and read(path("more")) == b"nbe\n" and words("more") == [b"ne\n"]
    m.type(":forget<CR>"); yield "until they are forgotten", m.until(lambda: words("more") == [], 3); leave(m)

    m = start("theirs", b"one\n"); m.type("x"); m.until(lambda: words("theirs")); killed(m); path("theirs", b"somebody's\n"); m = start("theirs"); m.type(":recover<CR>")
    yield "words from an older page say so", m.says("changed since") and m.term.row(0) == "ne"
    m.type("ix<Esc>:w<CR>"); yield "and :w does not write them over somebody's work", m.says("changed on disk") and read(path("theirs")) == b"somebody's\n"
    m.until(lambda: b"xne\n" in words("theirs")); killed(m); m = start("theirs"); m.type(":recover<CR>")
    yield "also when they were changed and lost once more", m.says("changed since") and m.term.row(0) == "xne"
    m.type(":w!<CR>"); yield "but :w! does", m.says("saved") and read(path("theirs")) == b"xne\n"; leave(m)

    one = start("two", b"one\n"); one.type("iA<Esc>"); one.until(lambda: words("two") == [b"Aone\n"]); two = start("two")
    yield "a second editor hears of the first", two.says("another rustvim has unsaved words")
    two.type(":recover<CR>"); shut = two.says("no unsaved words"); two.type(":forget<CR>"); yield "and can neither take nor delete its words", shut and two.says("no unsaved words") and words("two") == [b"Aone\n"]
    two.type("iB<Esc>"); yield "each has a file of its own", two.until(lambda: words("two") == [b"Aone\n", b"Bone\n"])
    killed(one); killed(two); m = start("two"); yield "and both are there after a kill", m.says(":recover")
    m.type(":forget<CR>"); yield ":forget asks which one, when none was shown", m.says("2 ") and len(words("two")) == 2
    m.type(":recover<CR>"); new = m.until(lambda: m.term.row(0) == "Bone"); m.type(":recover<CR>"); yield ":recover shows the newest, and again the one before", new and m.until(lambda: m.term.row(0) == "Aone")
    m.type(":forget<CR>"); yield "and :forget deletes the one on the screen", m.until(lambda: b"Bone\n" in words("two") and m.says("deleted")); leave(m)
    yield "and no other", words("two") == [b"Bone\n"]

    # A file that grows over the limit fails as on a full disk.
    def full(): signal.signal(signal.SIGXFSZ, signal.SIG_IGN); resource.setrlimit(resource.RLIMIT_FSIZE, (4000, 4000))
    m = start("full", b"one\n", first=full); m.type("x"); m.until(lambda: words("full")); m.type("yy2000p")
    yield "a full disk is said, and the text stays", m.says("not kept") and "[+]" in m.status()
    yield "and the last words that had room are whole", words("full") == [b"ne\n"]
    m.type("u"); m.type("ix"); yield "and once there is room it goes on", m.until(lambda: words("full") == [b"xne\n"], 5); m.type("<Esc>"); leave(m)
    m = start("cut", b"one\n" * 1500, first=full); m.type("ix<Esc>:w<CR>"); cut = m.says("cut short"); m.type("jdG"); kept = m.until(lambda: words("cut") == [b"xone\n"], 5); killed(m)
    m = start("cut"); m.type(":recover<CR>"); yield "after a save that cut the page short and a kill the words come back", cut and kept and m.says("changed since") and m.term.row(0) == "xone"
    m.type(":w<CR>"); refused = m.says("changed on disk"); m.type(":w!<CR>"); yield "and go over what is left of the page only at :w!", refused and m.says("saved, 5 bytes") and read(path("cut")) == b"xone\n"; leave(m)
    path("no-folder", b""); m = start("nowhere", b"one\n", env={"HOME": path("no-folder")}); m.type("x")
    yield "a folder that can't be made is said", m.says("not kept"); m.type(":w<CR>"); yield "and the page can be saved", m.says("saved, 3 bytes"); leave(m)

    crlf = (BOM + "a\r\nb\r\n").encode(); m = start("crlf", crlf); m.type("x"); m.until(lambda: words("crlf")); killed(m); m = start("crlf"); m.type(":recover<CR>:w<CR>")
    yield "line ends and a byte order mark come back", m.says("saved") and read(path("crlf")) == (BOM + "\r\nb\r\n").encode(); leave(m)
    m = start("both", b"a\r\nb\nc\r\n"); m.type("jdd"); m.until(lambda: words("both")); killed(m); m = start("both"); m.type(":recover<CR>:w<CR>")
    yield "a CR that is part of the text too", m.says("saved") and read(path("both")) == b"a\r\nc\r\n"; leave(m)
    def lost(name, *typed):
        """One text that was kept for each of these keys, by programs that were killed."""
        path(name, b"one\n"); ms = []
        for n, keys in enumerate(typed): m = start(name); m.type(keys); m.until(lambda: len(words(name)) > n); ms.append(m)
        for m in ms: killed(m)
        return start(name)
    m = lost("again", "x"); m.type(":recover<CR>:w<CR>"); m.says("saved"); m.type("iA<Esc>:w<CR>"); m.until(lambda: read(path("again")) == b"Ane\n"); m.type("u")
    yield "words that were saved once and are unsaved again are kept again", m.until(lambda: words("again") == [b"ne\n"], 3); leave(m)
    m = lost("other", "iA<Esc>", "iB<Esc>"); m.type(":recover<CR>:w<CR>"); m.says("saved"); m.type(":forget<CR>")
    yield ":forget deletes no text that was not shown", m.says(":recover shows which") and words("other") == [b"Aone\n"]; leave(m)
    m = lost("twice", "iA<Esc>", "iB<Esc>"); m.type(":recover<CR>:forget<CR>"); told = m.says("deleted, 1 more, :w or :q!"); m.type(":forget<CR>"); refused = m.says(":recover shows which"); leave(m)
    yield "also not when it is typed twice", told and refused and words("twice") == [b"Aone\n"]
    # A folder that takes no file fails as a full disk does, and there is room again when it takes one.
    m = start("room", b"one\n"); os.chmod(folder, 0o500); m.type("x"); told = m.says("not kept"); os.chmod(folder, 0o700); m.p.send_signal(signal.SIGHUP); m.end()
    yield "words that had no room are written at the end, without another key", told and words("room") == [b"ne\n"]
    m = start("retry", b"one\n"); os.chmod(folder, 0o500); m.type("x"); m.says("not kept"); os.chmod(folder, 0o700)
    yield "and before it, once there is room", m.until(lambda: words("retry") == [b"ne\n"], 4)
    m.type(":w<CR>"); m.says("saved"); m.until(lambda: words("retry") == []); os.chmod(folder, 0o500); m.type("x"); first = m.says("not kept"); m.type(":w<CR>"); m.says("saved"); time.sleep(1.2); m.type("ix<Esc>")
    yield "after a save it is said anew when there is no room", first and m.says("not kept"); os.chmod(folder, 0o700); leave(m)
    m = start("half", b"one\n"); m.type("x"); m.until(lambda: words("half")); killed(m); name = [n for n in os.listdir(folder) if n.startswith("half.")][0]; os.rename(folder + "/" + name, folder + "/" + name + ".new"); m = start("half")
    shown = m.says(":recover"); m.type(":recover<CR>"); shown = shown and m.until(lambda: m.term.row(0) == "ne"); m.type(":forget<CR>"); m.says("deleted"); leave(m)
    yield "words from a kill in the middle of the first write can be seen and deleted", shown and not [n for n in os.listdir(folder) if n.startswith("half.")]
    m = start("twin", b"one\n"); m.type("x"); m.until(lambda: words("twin")); killed(m); name = [n for n in os.listdir(folder) if n.startswith("twin.")][0]
    with open(folder + "/" + name + ".new", "wb") as f: f.write(b"n")
    m = start("twin", b"ne\n"); m.settle()
    yield "words that the page says already go, and what a kill left half beside them", "recover" not in m.message() and not [n for n in os.listdir(folder) if n.startswith("twin.")]; leave(m)
    # The second program has read a page that says the same as the words, and then that page is gone.
    one = start("gone", b"one\n"); one.type("x"); one.until(lambda: words("gone")); path("gone", b"ne\n"); two = start("gone"); killed(one); path("gone", b"other\n"); two.type(":recover<CR>")
    yield "words are not taken for saved when the page says something else by now", two.says("changed since") and words("gone") == [b"ne\n"]; leave(two)
    m = start("bytes", b"a bcb\nx\n"); m.type("qafbxqj\"ap"); m.settle(); there = m.until(lambda: any(b"\x80" in w for w in words("bytes"))); killed(m); m = start("bytes"); m.type(":recover<CR>")
    yield "and bytes that are not UTF-8", there and m.until(lambda: m.term.row(1) == "xfb<80><fd>5x"); leave(m)
    m = start("target", b"one\n"); m.type("x"); m.until(lambda: words("target")); killed(m); os.symlink(path("target"), path("link")); m = Modal("./link"); m.ready()
    yield "a link and another way to write the name lead to the same words", m.says(":recover"); leave(m)
    f = path("long" * 60, b"one\n"); m = Modal(f); m.ready(); m.type("x"); m.settle(1.2); killed(m); m = Modal(f); m.ready(); yield "a name as long as a name can be", m.says(":recover"); leave(m)


def stray():
    f = path("stray", b"a bcb\nx\n"); m = Modal(f); m.ready(); m.type("qafbxqj\"ap")
    yield "bytes that are not UTF-8 are drawn as Neovim draws them", m.until(lambda: m.term.row(1) == "xfb<80><fd>5x")
    m.type(":w<CR>"); m.says("saved")
    yield "saving them makes the text clean, and u unsaved again", m.until(lambda: "[+]" not in m.status()) and m.type("u") and m.until(lambda: "[+]" in m.status())
    m.type("<C-r>:q<CR>"); yield "and :q leaves when they are back", m.end() == 0
    f = path("private", ("a%s\n" % chr(0x10FFFD)).encode()); before = read(f); m = Modal(f); code = m.end()
    yield "a file that has the characters which stand for them is refused, since a save would change them", code == 1 and read(f) == before


def macros():
    def play(macro, keys, lines=b"one\ntwo\n", spoil=False):
        """Takes the macro from the first line of the file into register a and types the keys on the second."""
        f = path("macro", macro + b"\n" + lines); m = Modal(f); m.ready(); m.type("0\"ay$j0")
        if spoil: path("macro", b"other\n")
        m.type(keys); return m, f
    m, f = play(b"x:w\r:q\r", "@a")
    yield "a macro with :w and :q saves and then leaves", m.end() == 0 and read(f) == b"x:w\r:q\r\nne\ntwo\n"
    m, f = play(b"x:w\rx", "@a"); m.says("saved"); m.type(":q<CR>"); held = m.says("not saved"); m.type(":q!<CR>"); m.end()
    yield ":w in a macro saves the text as it is at that moment, and the macro goes on", held and read(f) == b"x:w\rx\nne\ntwo\n"
    m, f = play(b"x:w\rx", "@a", spoil=True)
    yield "a :w that fails ends the macro", m.says("changed on disk") and m.term.row(1) == "ne" and read(f) == b"other\n"
    m.type("u"); yield "and u takes back what it did", m.until(lambda: m.term.row(1) == "one")
    m.type(":q!<CR>"); m.end()
    m, f = play(b"x:nope\rx", "3@a")
    yield "a line that nobody knows ends a macro with a count", m.says("nope") and m.term.row(1) == "ne"
    m.type(":q!<CR>"); m.end()
    m, f = play(b"x:w\rx", "Vj@a"); m.says("saved"); m.type(":q!<CR>"); m.end()
    yield "a macro on selected lines saves in each of them", read(f) == b"x:w\rx\ne\nwo\n"


def screen():
    wide = "日本語" * 20
    f = path("screen", ("a\tb\x01\x85\n" + "x" * 100 + "end\n" + wide + "\n" + "".join("line %d\n" % n for n in range(4, 101))).encode())
    m = Modal(f, size=(40, 12)); m.ready()
    row = lambda y, s: m.until(lambda: m.term.row(y) == s)
    at = lambda x, y, shape=2: m.until(lambda: (m.term.x, m.term.y, m.term.shape) == (x, y, shape))
    word = lambda w: m.until(lambda: w in m.status().split())
    yield "tabs and control characters are drawn as in the contract", row(0, "a       b^A<85>")
    yield "a long line is cut at the edge", row(1, "x" * 40) and row(9, "line 10")
    m.type("l"); yield "on a tab the cursor stands on its last column", at(7, 0) and word("1:8")
    m.type("i"); yield "and on its first one while typing, with a bar", at(1, 0, 6) and word("1:2") and word("INSERT")
    m.type("<C-o>"); yield "after CTRL-O the mode is in brackets", word("(INSERT)") and at(7, 0)
    m.type("<Esc><Esc>R"); yield "replace mode has an underline", word("REPLACE") and at(0, 0, 4)
    m.type("<Esc>r"); yield "while r waits the mode is NORMAL and the command is shown", word("NORMAL") and word("r") and at(0, 0)
    m.type("a2\"a"); yield "an unfinished command is shown", m.until(lambda: '2"a' in m.status())
    m.type("<Esc>j$"); yield "the view moves sideways with the cursor", at(39, 1) and row(1, "x" * 37 + "end")
    yield "half of a wide character is not drawn, at both edges", row(2, " " + wide[32:51])
    m.type("j$"); yield "the cursor stands on the first column of a wide character", at(38, 2) and row(2, wide[40:]) and word("3:119")
    m.type("0"); yield "and back", row(1, "x" * 40) and at(0, 2)
    m.type("G"); yield "and down", m.until(lambda: "line 100" in [m.term.row(y) for y in range(10)]) and word("100:1")
    m.type("gg"); yield "and up", row(0, "a       b^A<85>")
    m.type(":50s/line"); yield "the first match is seen while a :s is typed", m.until(lambda: "line 50" in [m.term.row(y) for y in range(10)]) and at(9, 11, 6)
    m.type("<Esc>"); yield "and after it the view is back", row(0, "a       b^A<85>") and at(0, 0)
    m.type("jjji"); m.type("ab"); yield "a changed text is marked", m.until(lambda: "[+]" in m.status()) and row(3, "abline 4")
    m.type("<Esc>u"); yield "and not when it is as before", m.until(lambda: "[+]" not in m.status())
    m.type("qa"); yield "a macro that records is shown", m.until(lambda: "recording @a" in m.status())
    m.type("q:abc"); yield "a line is typed in the last row, with a bar", m.until(lambda: m.message() == ":abc") and at(4, 11, 6) and word("COMMAND")
    m.type("x" * 50); yield "and its end is seen when it is long", m.until(lambda: m.message() == "x" * 39) and at(39, 11, 6)
    m.type("<CR>"); first = m.until(lambda: "abcxxx" in m.message()); m.type("j")
    yield "a message goes away with the next key", first and m.until(lambda: m.message() == "")
    m.settle(); n = len(m.raw); time.sleep(0.6); m.type("<Esc>gg"); m.type("k"); m.settle()
    idle = len(m.raw); m.type("k"); m.settle()
    yield "an idle program and a key that changes nothing draw nothing", n < idle == len(m.raw)
    clears = m.term.clears; m.type("jx"); m.settle()
    yield "a change draws only what changed", m.term.clears == clears and len(m.raw) - idle < 600
    yield "every picture is one synchronized update", m.raw.count(b"\x1b[?2026h") == m.raw.count(b"\x1b[?2026l") > 5
    for size in ((60, 20), (7, 3), (3, 2), (1, 1), (80, 24)):
        n = m.term.clears; m.resize(*size)
        yield "a new size of %d by %d is drawn at once" % size, m.until(lambda: m.term.clears > n) and m.p.poll() is None
        m.settle(0.05)
        m.type("jlivx<Esc>vjj<Esc>k:x<Esc>")
        yield "and keys work in it", m.taken() and m.p.poll() is None
    m.type("gg"); yield "the text is there again afterwards", m.until(lambda: m.term.row(9) == "line 10")
    m.type(":q!<CR>"); yield "and it leaves", m.end() == 0


def early():
    path("early", b"\n".join([b"0123456789" * 30] * 60)); m = Modal("early", size=(300, 60))
    time.sleep(1)  # nobody reads, so the program stands in the middle of writing its first picture
    m.resize(30, 5)
    yield "a new size during the first picture is noticed", m.until(lambda: m.term.clears and m.term.row(3).endswith("1:1"), 5)
    for n in range(3):
        # Nobody reads a big picture, so the program is held up in the middle of it and learns of both at the same time.
        m.settle(0.1); m.resize(300, 60); time.sleep(0.5); os.write(m.master, b"l"); m.resize(40 + n, 6)
        good = m.until(lambda: m.term.clears and m.term.row(4).endswith("1:%d" % (n + 2)) and m.term.row(0) == ("0123456789" * 5)[:40 + n], 3)
        yield "a key and a new size at the same time are both noticed, %d" % n, good
    m.p.kill(); m.end()


def size():
    f = path("many", "".join("line %d of a file that is long\n" % n for n in range(10000)).encode())
    m = Modal(f); m.ready(); m.type("5000Gzz"); m.settle(); times = []
    for k in tokens("ihello world<Esc>jjddkwx" * 3):
        n, start = len(m.raw), time.time(); os.write(m.master, sent(k))
        m.until(lambda: len(m.raw) > n); times.append(time.time() - start); m.settle(0.01)
    typical = sorted(times)[len(times) // 2]
    yield "a key in a file of 10,000 lines is on the screen in %.1f ms, 30 at most" % (typical * 1000), typical < 0.03
    m.type(":q!<CR>"); m.end()
    f = path("huge", b"a line of text\n" * 100000); m = Modal(f); m.ready(); m.type("Gox<Esc>ggdd:w<CR>")
    yield "a file of 100,000 lines", m.says("saved") and read(f) == b"a line of text\n" * 99999 + b"x\n"
    m.type(":q<CR>"); m.end()
    f = path("paste", b""); m = Modal(f); m.ready(); m.type("i"); text = "".join("word %d " % n + "\r" * (n % 9 == 0) for n in range(700))[:5000]
    data = text.encode()
    while data:  # as a terminal does, which reads the picture while it sends
        data = data[os.write(m.master, data[:200]):]; m.until(m.taken)
    m.type("<Esc>:w<CR>")
    yield "a paste of 5,000 characters", m.says("saved") and read(f).decode() == text.replace("\r", "\n") + "\n"
    m.type(":q<CR>"); m.end()


# adrs/terminal.md, written out here again on purpose: a check that reads the colours from the program would prove nothing.
NEON, DEEP = (184, 44, 255), (55, 13, 77)
PURPLE, BLUE, PINK, BAR, CHOSEN, RED = (168, 112, 255), (0, 176, 255), (255, 94, 135), (30, 20, 48), (50, 34, 77), (255, 92, 92)
BRIGHT, NAME, DIM = (230, 230, 230), (176, 176, 186), (150, 150, 150)


def colours():
    path("colours", b"one two\nthree\n"); f = "./colours"
    for where, env in (("in a ph pane", {"PH_PANE": "1"}), ("elsewhere", {}), ("with NO_COLOR", {"NO_COLOR": "1"})):
        pane, plain = "PH_PANE" in env, "NO_COLOR" in env
        m = Modal(f, env=env); m.ready(); m.settle()
        style = lambda text, y=22: m.term.cells[y][m.term.row(y).index(text)][1]
        grounds = {s[1] for _, s in m.term.cells[22]}
        for keys, word, colour in (("", "NORMAL", PURPLE), ("i", "INSERT", BLUE), ("<Esc>R", "REPLACE", BLUE), ("<Esc>v", "VISUAL", PINK), ("<Esc>:", "COMMAND", PURPLE), ("<Esc>", "NORMAL", PURPLE)):
            m.type(keys); m.until(lambda: word in m.status()); m.settle()
            want = PLAIN if plain else (NEON, DEEP, True, False) if pane else (BAR, colour, True, False)
            yield "%s: the piece of %s" % (where, word), style(word) == want
        yield "%s: the ground of the status line" % where, grounds == ({None} if plain else {DEEP} if pane else {BAR, PURPLE})
        m.type("qaA!<Esc>:nope<CR>"); m.says("nope"); m.settle()
        bar = None if plain else DEEP if pane else BAR
        for text, own, neon in (("./", DIM, BRIGHT), ("colours", NAME, BRIGHT), ("[+]", PINK, NEON), ("recording @a", BLUE, NEON), ("2 lines", DIM, BRIGHT), ("1:8", BRIGHT, BRIGHT)):
            yield "%s: %s in the status line" % (where, text), style(text)[:2] == (None if plain else neon if pane else own, bar)
        yield "%s: an error is red" % where, style("nope", 23) == (PLAIN if plain else (RED, None, False, False))
        m.type(":x"); m.until(lambda: m.message() == ":x")
        yield "%s: the sign in front of a typed line" % where, style(":", 23)[0] == (None if plain else NEON if pane else PURPLE)
        m.type("<Esc>jv"); m.until(lambda: "VISUAL" in m.status()); m.settle()
        yield "%s: what is selected" % where, m.term.cells[1][m.term.x][1] == ((None, None, False, True) if plain else (BRIGHT, DEEP if pane else CHOSEN, False, False))
        used = {c for row in m.term.cells for _, s in row for c in s[:2]} - {None}
        yield "%s: no other colour on the screen" % where, used <= (set() if plain else {NEON, DEEP, BRIGHT} if pane else {BAR, CHOSEN, PURPLE, BLUE, PINK, BRIGHT, NAME, DIM})
        m.type("<Esc>:q!<CR>"); m.end()
        yield "%s: the raw output has %s colour" % (where, "no" if plain else "exact"), (b"[38;" in m.raw or b";38;" in m.raw) != plain


def motion():
    path("motion", b"text\n"); m = Modal("motion"); m.ready(); m.settle()
    seen, start = [], time.time(); m.type("ia")
    while m.pump(0.3): seen.append((time.time() - start, m.term.cells[22][0][1][1], m.term.row(0)))
    between = {g for _, g, _ in seen} - {PURPLE, BLUE}
    yield "the piece of the mode goes to its colour in steps", len(between) > 2 and seen[-1][1] == BLUE and m.term.row(22).startswith(" INSERT   motion")
    yield "in 200 ms, and then nothing is drawn: %d ms" % (seen[-1][0] * 1000), 0.1 < seen[-1][0] < 0.35
    yield "a key does not wait for it", any(text == "atext" and ground != BLUE for _, ground, text in seen)
    x = lambda: m.term.row(22).index("motion")
    seen, words = {x()}, set(); os.write(m.master, sent("<C-o>"))
    while m.pump(0.3): seen.add(x()); words.add(m.term.row(22).split()[0])
    yield "it goes to its width, and the name with it", seen >= {10, 11, 12} and x() == 12
    yield "the word is whole in every picture", words <= {"INSERT", "(INSERT)"}
    m.type("<Esc>:q!<CR>"); m.end()


def selection():
    f = path("select", "one two\n\n\tx日本y\nlonger line here\n".encode()); m = Modal(f); m.ready()
    def lit(*rows):
        """Whether these columns of the first rows stand on the ground of the selection, and nothing else does."""
        return m.until(lambda: [[x for x in range(80) if m.term.cells[y][x][1][1] == CHOSEN] for y in range(5)] == [list(r) for r in rows] + [[]] * (5 - len(rows)))
    m.type("wvh"); yield "v from the right to the left", lit(range(3, 5))
    m.type("<Esc>0vl"); yield "v to the right", lit(range(0, 2))
    m.type("jj"); yield "v over lines, their ends and a tab", lit(range(8), range(1), range(8))
    m.type("l"); yield "one more", lit(range(8), range(1), range(9))
    m.type("l"); yield "a wide character is selected as a whole", lit(range(8), range(1), range(11))
    m.type("V"); yield "V takes whole lines and their ends", lit(range(8), range(1), range(15))
    m.type("<Esc>gg0l<C-v>jjj"); yield "a block has its columns in every line that is long enough", lit(*[range(1, 2), [], range(1, 2), range(1, 2)])
    m.type("<Esc>gg0<C-v>jjj$"); yield "a block to the ends of its lines", lit(range(7), [], range(14), range(16))
    m.type("<Esc>"); yield "and nothing after it", lit()
    m.type(":q!<CR>"); m.end()


def pasted():
    """What a terminal sends for a paste, once it is asked to mark it."""
    def paste(m, text): os.write(m.master, b"\x1b[200~" + text.encode() + b"\x1b[201~"); m.until(m.taken)
    f = path("pasted", b"one\ntwo\n"); m = Modal(f); m.ready(); yield "the terminal is asked to mark a paste", bool(m.term.modes.get(2004))
    for what, keys in (("in normal mode", ""), ("after an operator", "d"), ("while r waits", "r"), ("on selected text", "v")):
        m.type(keys); paste(m, "xdd:wq\r")
        yield "a paste %s changes nothing and says why" % what, m.says("insert mode") and m.term.row(0) == "one" and read(f) == b"one\ntwo\n"
        m.type("<Esc>")
    m.type("i"); paste(m, "a\x1bdd\r\nb\tc\rd "); m.type("<Esc>:w<CR>")
    yield "in insert mode it is text, whatever stands in it", m.says("saved") and read(f) == b"add\nb\tc\nd one\ntwo\n"
    m.type("gg0R"); paste(m, "zz"); m.type("<Esc>:w<CR>")
    yield "and in replace mode it replaces", m.until(lambda: read(f) == b"zzd\nb\tc\nd one\ntwo\n")
    m.type(":"); paste(m, "q!\rx"); yield "on the line after : its first line is typed and does not run", m.until(lambda: m.message() == ":q!") and m.settle().p.poll() is None
    m.type("<Esc>:q<CR>"); yield "and on leaving the terminal is as it was", m.end() == 0 and m.put_back() and m.term.modes.get(2004) is False


RULES = [opening, leaving, saving, kept, stray, macros, pasted, screen, early, size, colours, motion, selection]


def results():
    """For make test: the checks under their source of truth, as check.py wants them."""
    os.makedirs(DIR, exist_ok=True)
    def late(*_): raise RuntimeError("no answer for %d s" % (6 * LIMIT))
    def ask(kind, group):
        out, old = [], signal.signal(signal.SIGALRM, late)
        try:
            signal.alarm(6 * LIMIT)
            for what, ok in group(): out.append((5, None if ok else "terminal, %s: %s" % (kind, what))); signal.alarm(6 * LIMIT)
        except Exception as e: out.append((5, "terminal, %s: %s: %s: %s" % (kind, group.__name__, type(e).__name__, e)))
        finally:
            signal.alarm(0); signal.signal(signal.SIGALRM, old)
            for p in Modal.started:
                if p.poll() is None: p.kill(); p.wait()
        return out
    only = os.environ.get("ONLY", "")
    out = [("Neovim, recorded: terminal", ask("beside Neovim", beside_neovim) if only in "beside_neovim" else []),
           ("our own rule: terminal", [r for g in RULES if only in g.__name__ for r in ask("our rule", g)])]
    shutil.rmtree(DIR)
    return out


if __name__ == "__main__":
    if sys.argv[1:] == ["record"]: record(); sys.exit()
    bad = played = 0
    for name, rs in results():
        fails = [m for _, m in rs if m]; bad += len(fails); played += len(rs)
        print("\n".join(["FAILS  " + m for m in fails] + ["%-30s %7d %7d" % (name, len(rs), len(rs) - len(fails))]))
    sys.exit(bool(bad) or not played)
