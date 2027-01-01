"""Neovim as the reference, asked with the same calls as the engine: text, key, state. Standard library only."""
import contextlib, os, re, select, signal, struct, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
NVIM = os.environ.get("NVIM", "/opt/homebrew/bin/nvim")
LIMIT = 10  # seconds for one key before it counts as a runaway
CASE = 120  # seconds for a whole case, whatever it hangs on


@contextlib.contextmanager
def case_limit(who):
    """The limit for one key does not end a case whose every key is slow, or a write that blocks. This fails it."""
    def late(*_): raise RuntimeError("%s took more than %d s for one case" % (who, CASE))
    signal.signal(signal.SIGALRM, late); signal.alarm(CASE)
    try: yield
    finally: signal.alarm(0)

# A second fence behind the generator, which never types a hazard: no other program starts and nothing is written outside the folder.
SANDBOX = '(version 1)(allow default)(deny process-fork)(deny file-write*)(allow file-write* (subpath "%s") (literal "/dev/null"))'


# --- msgpack, only what the RPC needs ---
def pack(o):
    if o is None: return b"\xc0"
    if o is True: return b"\xc3"
    if o is False: return b"\xc2"
    if isinstance(o, int): return b"\xd3" + struct.pack(">q", o)
    if isinstance(o, str): o = o.encode("utf-8", "surrogateescape")
    if isinstance(o, bytes): return b"\xdb" + struct.pack(">I", len(o)) + o
    if isinstance(o, (list, tuple)): return b"\xdd" + struct.pack(">I", len(o)) + b"".join(map(pack, o))
    return b"\xdf" + struct.pack(">I", len(o)) + b"".join(pack(k) + pack(v) for k, v in o.items())


NUM = {0xCA: ">f", 0xCB: ">d", 0xCC: ">B", 0xCD: ">H", 0xCE: ">I", 0xCF: ">Q", 0xD0: ">b", 0xD1: ">h", 0xD2: ">i", 0xD3: ">q"}
LEN = {0xC4: ">B", 0xC5: ">H", 0xC6: ">I", 0xD9: ">B", 0xDA: ">H", 0xDB: ">I", 0xDC: ">H", 0xDD: ">I", 0xDE: ">H", 0xDF: ">I",
       0xC7: ">B", 0xC8: ">H", 0xC9: ">I"}


def unpack(b, i):
    """Return (value, next index). IndexError or struct.error means that more bytes are needed."""
    t = b[i]; i += 1
    if t < 0x80: return t, i
    if t >= 0xE0: return t - 256, i
    if t in (0xC0, 0xC2, 0xC3): return {0xC0: None, 0xC2: False, 0xC3: True}[t], i
    if t in NUM: return struct.unpack_from(NUM[t], b, i)[0], i + struct.calcsize(NUM[t])
    if t < 0x90: kind, n = "map", t & 15
    elif t < 0xA0: kind, n = "arr", t & 15
    elif t < 0xC0: kind, n = "str", t & 31
    elif 0xD4 <= t <= 0xD8: kind, n = "ext", 1 << (t - 0xD4)
    else:
        n = struct.unpack_from(LEN[t], b, i)[0]; i += struct.calcsize(LEN[t])
        kind = "ext" if t in (0xC7, 0xC8, 0xC9) else "arr" if t in (0xDC, 0xDD) else "map" if t in (0xDE, 0xDF) else "str"
    if kind in ("str", "ext"):
        i += kind == "ext"
        if i + n > len(b): raise IndexError
        return b[i:i + n].decode("utf-8", "surrogateescape"), i + n
    out = []
    for _ in range(n * (2 if kind == "map" else 1)):
        v, i = unpack(b, i); out.append(v)
    return (out if kind == "arr" else dict(zip(out[::2], out[1::2]))), i


class Timeout(Exception): pass


# --- what is run inside Neovim ---
# More room for messages and no wait after them, so that no prompt eats a key.
QUIET = "set cmdheight=3 messagesopt=wait:0,history:500 noshowmode"
# The built-in mappings of two and more keys (gc, gra, ]d) are not in version 1, and with them a g or ] is not taken before the next key.
# The first key of a command that leaves the editor or the window does nothing, for text that runs as commands after a failed change.
# on_key counts the typed keys and forgets the error of the key before, unless it shows that an empty pattern was not empty (see OLD). SafeState comes just before Neovim waits, and not while a macro plays.
WATCH = r"""
local ch, old = ...
local taken = 0
for _, m in ipairs(vim.fn.maplist()) do
  if vim.fn.strchars(m.lhs) > 1 and not m.lhs:match('^<[^<>]+>$') then
    pcall(vim.keymap.del, m.mode == ' ' and {'n', 'x', 'o'} or vim.split(m.mode, ''), m.lhs)
  end
end
for _, k in ipairs({'Z', 'K', '!', '<C-z>', '<C-w>', '<C-]>', '<C-^>'}) do vim.keymap.set({'n', 'x'}, k, '<Ignore>') end
vim.on_key(function(_, typed) 
  if typed == '' then return end
  if vim.v.errmsg:find(old, 1, true) then Leaked = old end
  taken = taken + 1 vim.v.errmsg = '' vim.rpcnotify(ch, 'key', taken)
end)
vim.api.nvim_create_autocmd('SafeState', {callback = function() vim.rpcnotify(ch, 'safe', taken, vim.api.nvim_get_mode().mode) end})
"""
READ = r"""
local f, s = vim.fn, {regs = {}, marks = {}}
local function pos(p) local q = f.getpos(p) return q[2] .. ' ' .. q[3] - 1 end
s.lines, s.eol, s.empty = vim.api.nvim_buf_get_lines(0, 0, -1, true), vim.bo.eol, f.wordcount().bytes == 0
s.cursor, s.want = pos('.'), f.winsaveview().curswant
local own = f.getreginfo('"')
for r in ('"0123456789-abcdefghijklmnopqrstuvwxyz./:+'):gmatch('.') do
  local i = f.getreginfo(r)
  if i.regcontents then s.regs[r] = {i.regtype, i.regcontents} end
end
-- Reading "+ puts what the clipboard holds in place of the last yank to it, also for "", so that yank is put back.
if own.regcontents and (own.points_to == '+' or own.points_to == '*') then
  local kept = vim.g.kept
  f.setreg(own.points_to, {regcontents = own.regcontents, regtype = own.regtype})
  vim.g.kept = kept
end
for m in ("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ[]<>^.'"):gmatch('.') do
  if f.getpos("'" .. m)[2] > 0 then s.marks[m] = pos("'" .. m) end
end
local m = f.mode()
if m == 'v' or m == 'V' or m == '\22' then s.visual = m .. ' ' .. pos('v') .. ' ' .. pos('.') end
s.recording, s.cmdline, s.err, s.seq = f.reg_recording(), f.getcmdtype() .. f.getcmdline(), vim.v.errmsg, f.undotree().seq_cur
s.leaked = Leaked
return s
"""

# Every match inside one line, as matchbufline finds them. It does not look over a line end.
MATCHES = r"""
local first, last, pat = ...
local out, n = {}, vim.api.nvim_buf_line_count(0)
first = math.max(first, 1)
if pat == '' then pat = vim.fn.getreg('/') end
-- A pattern that may look over a line end is not for matchbufline, so there is no answer.
if pat:find('\\n') or pat:find('\\_') then return '?' end
if first > n or first > last or pat == '' then return out end
local ok, found = pcall(vim.fn.matchbufline, vim.fn.bufnr(), pat, first, math.min(last, n))
for _, m in ipairs(ok and found or {}) do out[#out + 1] = {m.lnum, m.byteidx, m.byteidx + #m.text} end
return out
"""

# --- the reset, all of it here ---
# No command can clear the last change, insert, substitute, command line, macro and visual size. They are set to a known value instead, by
# typing PRIME on a scratch text. All of it holds OLD, a character that no case types, so a case that reaches for something from before
# its start shows it, and is asked again in a new Neovim.
OLD = chr(0xE041)  # not U+E000: Neovim keeps the byte 80 in another spelling in "."
# The first yl is for zy: Neovim keeps leaving out trailing blanks from deleted blocks until the next y.
# The 0 at the end is for d<C-v>gg: whether a line motion takes its last character is left from the motion before it.
PRIME = "ylqzq@z:s/%s/%s/<CR>vdi%s<Esc>0" % (OLD, OLD, OLD)
LEFT = {"reg .": "v " + OLD, "reg :": "v s/%s/%s/" % (OLD, OLD), "reg /": "v " + OLD, "reg z": "v i" + OLD + "\\x1b"}
RESET = r"""
local file, old = ...
local f = vim.fn
for r in ('0123456789-abcdefghijklmnopqrstuvwxyz"'):gmatch('.') do f.setreg(r, '', 'v') f.setreg(r, {}, 'v') end  -- an emptied register still remembers that it was linewise
f.setreg('z', 'i' .. old .. '\27', 'v')
vim.cmd("let g:kept = [[], 'v']")
f.setreg('/', old)
vim.v.searchforward, Leaked = 1, nil
f.setcharsearch({char = '', forward = 1, ['until'] = 1})
f.histdel(':') f.histdel('/')
vim.cmd('silent! only | silent! %bwipeout! | delmarks A-Z0-9')
vim.cmd('silent edit ' .. file)
vim.cmd('clearjumps') f.visualmode(1)
"""
# The jump mark on an indented first line depends on how Neovim was started.
START = "call cursor(1, 1) | call setpos(\"''\", [0, 1, 1, 0])"
# A count before v uses the size of the last visual area, which cannot be marked. What . repeats from the case before is marked, but u takes the mark away. gn without a pattern looks for OLD and
# does not say that it finds none. Q without a recording plays what PRIME recorded, and u takes that away too.
NEEDS_NEW = re.compile(r"\d([vV]|<C-v>)|\..*[uU]|g[nN]|Q.*[uU]")


# Keys that usually wait for more in normal mode. Neovim is asked about them at once, which halves the time of a case.
STARTS = tuple("\"123456789dcygzfFtTrmq@'`[]") + ("<lt>", ">", "\x16", "\x07", "\x12", "\x0f")


def tokens(keys): return re.findall(r"<[^<>]+>|.", keys, re.S)


# What a case does to the editor from outside, between two keys: a line of PROTOCOL.md that is no key, written in the keys as <indent 4 1>.
SET = ("<indent ", "<matches ", "<cursor ", "<register ")


def unhex(s): return bytes.fromhex(s).decode()


def esc(s):
    """The protocol's way to write a text on one line."""
    if s.isprintable() and "\\" not in s: return s
    return "".join("\\\\" if c == "\\" else "\\n" if c == "\n" else "\\x%02x" % (ord(c) & 255) if ord(c) < 32 or ord(c) == 127 or 0xDC80 <= ord(c) <= 0xDCFF
                   else c for c in s)


def unesc(s):
    return re.sub(r"\\(x..|.)", lambda m: "\n" if m[1] == "n" else "\\" if m[1] == "\\" else chr(int(m[1][1:], 16) + (0xDC00 if m[1][1:] > "7f" else 0)), s)


class Nvim:
    """One Neovim, kept for many cases. With fresh=True each text gets a new one."""
    def __init__(self, fresh=False):
        self.fresh, self.p = fresh, None
        self.dir = os.path.realpath("%s/tmp/check/%d-%d" % (ROOT, os.getpid(), fresh))
        os.makedirs(self.dir, exist_ok=True)

    def start(self):
        self.close()
        d = self.dir
        env = {"HOME": d, "TERM": "xterm-256color", "LANG": "en_US.UTF-8", "PATH": "/nonexistent", "SHELL": "/usr/bin/false", "XDG_RUNTIME_DIR": d}
        for k in ("CONFIG", "DATA", "STATE", "CACHE"): env["XDG_%s_HOME" % k] = d + "/" + k.lower()
        self.p = subprocess.Popen(["/usr/bin/sandbox-exec", "-p", SANDBOX % d, NVIM, "--embed", "-u", "NONE", "-i", "NONE", "-n"],
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=env, cwd=d)
        self.buf, self.n, self.replies, self.taken, self.safe, self.used = b"", 0, {}, 0, 0, False
        self.last, self.mode = "", "n"
        # Starting is not part of a case, and a busy machine once took more than 5 seconds for it.
        self.call("nvim_ui_attach", 80, 24, {"ext_linegrid": True}, limit=60)
        self.call("nvim_command", "source " + HERE + "/options.vim", limit=60)
        self.call("nvim_command", QUIET)
        self.lua(WATCH, self.call("nvim_get_chan_info", 0)["id"], OLD)

    def close(self):
        if not self.p: return
        self.p.kill(); self.p.wait(); self.p.stdout.close()
        try: self.p.stdin.close()  # it may still hold keys that nobody will read
        except OSError: pass
        self.p = None

    def pump(self, wait):
        fd = self.p.stdout.fileno()
        if not select.select([fd], [], [], max(0, wait))[0]: return
        d = os.read(fd, 1 << 20)
        if not d: raise EOFError("nvim is gone")
        self.buf += d; i = 0
        while i < len(self.buf):
            try: m, i = unpack(self.buf, i)
            except (IndexError, struct.error): break
            if m[0] == 1: self.replies[m[1]] = m
            elif m[1] == "key": self.taken = m[2][0]
            elif m[1] == "safe": self.safe, self.mode = m[2]
        self.buf = self.buf[i:]

    def call(self, method, *args, limit=LIMIT):
        self.n += 1; n = self.n; end = time.time() + limit
        os.write(self.p.stdin.fileno(), pack([0, n, method, args]))
        while n not in self.replies:
            if time.time() > end: raise Timeout
            self.pump(end - time.time())
        m = self.replies.pop(n)
        if m[2]: raise RuntimeError(m[2])
        return m[3]

    def lua(self, code, *a): return self.call("nvim_exec_lua", code, a)

    # --- the three calls ---
    def text(self, t):
        """A new editor that holds t."""
        if self.fresh or not self.p: self.start()
        with open(self.dir + "/text", "wb") as f: f.write(t.encode("utf-8", "surrogateescape"))
        with open(self.dir + "/scratch", "w") as f: f.write(OLD + "\n")
        if not self.fresh:
            if self.used:
                for _ in range(3): self.key("<Esc>")
                if self.call("nvim_get_mode")["mode"] != "n": self.start()
                if self.lua("return vim.fn.reg_recording()"): self.key("q")
            self.lua(RESET, "scratch", OLD)
            for k in tokens(PRIME): self.key(k)
            self.lua(RESET, "text", OLD)
        else: self.lua("vim.cmd('silent edit text')")
        self.call("nvim_command", START)
        self.used, self.asked = True, None

    def key(self, k):
        """Type one key and wait until Neovim waits for the next, and disturb it as little as possible. A key sent while a macro still plays,
        or a question between two keys, can change undo steps, marks and the text of a block insert."""
        # A recording keeps a control key given by name in another spelling than a typed one.
        if k.startswith(SET): return self.set(*k[1:-1].split(" "))
        if re.fullmatch(r"<C-[a-z\[\]^_]>", k): k = chr(ord(k[3].upper()) & 31)
        if k == "<": k = "<lt>"
        need, start, last, self.last = self.taken + 1, time.time(), self.last, k
        # In insert mode a question after a cursor key changes the text, and all but these keys end in SafeState, so there is no hurry to ask.
        ask = start + (2 if self.safe == self.taken and self.mode[0] in "iR" and k not in tuple("\x0f\x12\x16\x11\x07") else 0.001 if k in STARTS else 0.01)
        if self.call("nvim_input", k) != len(k.encode()): raise RuntimeError("nvim did not take all of " + k)
        while self.safe < need:
            now = time.time()
            if now > start + LIMIT: raise Timeout
            if now < ask: self.pump(ask - now); continue
            # In the middle of a command there is no SafeState. That is so while Neovim waits for a key, after an operator, a register or
            # CTRL-O, and after a visual @, whose mapping reads the register by itself.
            m = self.call("nvim_get_mode"); ask = now + 0.05
            middle = m["mode"][:2] in ("no", "ni") or last == '"' or k == "@" and m["mode"] == "V"
            if m["blocking"] or middle and last != "@" or now > start + 1 and self.taken >= need: return

    def set(self, what, *a):
        """The lines of PROTOCOL.md that are no keys, with Neovim's own calls."""
        if what == "cursor": self.call("nvim_win_set_cursor", 0, [min(max(int(a[0]), 1), self.call("nvim_buf_line_count", 0)), int(a[1])])
        if what == "register":
            t = unhex(a[1]) if len(a) > 1 else ""; kind = "V" if t.endswith("\n") else "v"; lines = (t[:-1] if kind == "V" else t).split("\n")
            self.lua("local name, lines, kind = ... if name == '+' or name == '*' then vim.g.kept = {lines, kind} else vim.fn.setreg(name, lines, kind) end", a[0], lines, kind)
        if what == "matches": self.asked = (int(a[0]), int(a[1]), unhex(a[2]) if len(a) > 2 else "")
        if what == "indent": self.call("nvim_command", "setlocal tabstop=%d shiftwidth=%d %sexpandtab" % (max(1, int(a[0])), max(1, int(a[0])), "" if a[1] == "1" else "no"))

    def state(self):
        m = self.call("nvim_get_mode")
        # Once in some thousand cases Neovim said this while it was still busy with the key.
        if m["blocking"]: self.pump(0.02); m = self.call("nvim_get_mode")
        s = {"mode": m["mode"].replace("\x16", "^V"), "pending": "1" if m["blocking"] else "0"}
        if m["blocking"]: return s
        r = self.lua(READ)
        nul = lambda l: l.replace("\n", "\0")
        s["text"] = "" if r["empty"] else esc("\n".join(map(nul, r["lines"])) + ("\n" if r["eol"] else ""))
        s["cursor"], s["want"], s["_seq"] = r["cursor"], str(r["want"]), r["seq"]
        for k, (kind, lines) in dict(r["regs"]).items():
            t = "\n".join(map(nul, lines)) + ("\n" if kind == "V" and lines else "")
            if t: s["reg " + k] = kind.replace("\x16", "^V") + " " + esc(t)
        for k, v in dict(r["marks"]).items(): s["mark " + k] = v
        if "visual" in r: s["visual"] = r["visual"].replace("\x16", "^V")
        if r["recording"]: s["recording"] = r["recording"]
        if r["cmdline"]: s["cmdline"] = esc(r["cmdline"])
        if r["err"]: s["message"] = esc(r["err"])
        if "leaked" in r: s["leaked"] = r["leaked"]
        if self.asked: m = self.lua(MATCHES, *self.asked); s["matches"] = m if m == "?" else ",".join("%d %d %d" % tuple(x) for x in m)
        if not self.fresh:
            for k, v in LEFT.items():
                if s.get(k) == v: del s[k]
        return s


CAP = 60  # steps of undo that are walked


def run(ed, text, keys, walk=None):
    """The states after the keys, after three Escapes, after each u and after each CTRL-R. For the reference walk is None and the walk ends
    with the first step that does nothing. Others get the same number of keys."""
    ed.text(text)
    for k in tokens(keys): ed.key(k)
    out, counts = [ed.state()], []
    if not walk and out[0]["mode"] != "n":  # reading the state was an event between two keys, so the walk starts from an undisturbed editor
        ed.text(text)
        for k in tokens(keys): ed.key(k)
    for _ in range(3): ed.key("<Esc>")
    out.append(ed.state())
    # 3A<C-r>a<Esc> with nothing in register a never leaves insert mode in Neovim, so there is nothing to walk.
    if not walk and out[-1]["mode"] != "n": walk = [0, 0]
    for i, k in enumerate(("u", "<C-r>")):
        n = 0
        while n < (walk[i] if walk else CAP):
            ed.key(k); out.append(ed.state()); n += 1
            if not walk and "_seq" not in out[-1]: raise RuntimeError("it waits for a key after " + k)
            if not walk and out[-1]["_seq"] == out[-2]["_seq"]: break
        counts.append(n)
    for s in out: s.pop("_seq", None)
    return out, counts


KEPT = NEW = None


def ask(text, keys):
    """Neovim's answer: {"states", "walk"}, or {"runaway": True}. It is the answer of a new Neovim, given by a kept one where that is the same."""
    global KEPT, NEW
    KEPT, NEW = KEPT or Nvim(), NEW or Nvim(fresh=True)
    for ed in (KEPT, NEW):
        if ed is KEPT and NEEDS_NEW.search(keys): continue
        try:
            with case_limit("Neovim"): states, walk = run(ed, text, keys)
        except Timeout:
            try: ed.call("nvim_input", "<C-c>", limit=1)
            except (Timeout, EOFError, OSError): pass
            ed.close()
            return {"runaway": True}
        except (EOFError, OSError, RuntimeError) as e:
            ed.close()
            if ed is NEW: raise RuntimeError("Neovim gave up on %r %r: %s" % (text, keys, e))
            continue
        if ed is NEW: ed.close()
        elif any(OLD in v for s in states for v in s.values()): continue
        return {"states": states, "walk": walk}


def close():
    for ed in (KEPT, NEW):
        if ed: ed.close()


if __name__ == "__main__":
    # Speaks PROTOCOL.md with Neovim behind it, so that the checks can be checked against the reference itself. An argument plants a fault.
    fault = sys.argv[1] if len(sys.argv) > 1 else ""
    ed, count, typed = Nvim(), 0, []
    for line in sys.stdin:
        cmd, _, arg = line.rstrip("\n").partition(" ")
        if cmd == "text": t = unesc(arg); ed.text(t); count, typed = 0, []
        elif cmd == "key":
            count += 1
            if not (fault == "key" and count == 3): ed.key(arg); typed.append(arg)
        elif "<%s " % cmd in SET:  # the text at its end is escaped here, and hex in the keys of a case
            f = line.rstrip("\n").split(" ", {"matches": 3, "register": 2}.get(cmd, -1)); n = {"matches": 3, "register": 2}.get(cmd, len(f))
            k = "<%s>" % " ".join(f[:n] + [unesc(x).encode().hex() for x in f[n:]]); ed.key(k); typed.append(k)
        elif cmd == "state":
            s = ed.state(); s.pop("_seq", None)
            for k in s:
                if fault == "register" and k == 'reg "' and s[k][0] == "V": s[k] = "v" + s[k][1:]
                if fault == "newline" and k == "text" and s[k].endswith("\\n"): s[k] = s[k][:-2]
                if fault == "cursor" and k == "cursor": l, c = s[k].split(); s[k] = "%s %d" % (l, int(c) + 1)
            if s["mode"] != "n":  # the read must not change what follows
                ed.text(t)
                for k in typed: ed.key(k)
            print("".join("%s %s\n" % kv for kv in s.items()) + "end", flush=True)
    ed.close()
