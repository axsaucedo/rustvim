"""Three ways to give keys to Neovim, one way to read the state back. No packages needed."""
import fcntl, os, pty, re, select, signal, socket, struct, subprocess, termios, time

NVIM = "/opt/homebrew/bin/nvim"
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(HERE + "/../../../../../..")
TMP = ROOT + "/tmp/typed-reference"
FLAGS = ["-u", "NONE", "-i", "NONE", "-n"]
LIMIT = 10  # seconds before a case counts as a runaway


def env(d):
    # The empty PATH and the false shell are a second fence: a yanked text played as a macro can spell K or gx.
    e = {"HOME": d, "TERM": "xterm-256color", "LANG": "en_US.UTF-8", "PATH": "/nonexistent", "SHELL": "/usr/bin/false"}
    for k in ("CONFIG", "DATA", "STATE", "CACHE"):
        e["XDG_%s_HOME" % k] = d + "/" + k.lower()
    e["XDG_RUNTIME_DIR"] = d
    return e


def workdir():
    d = "%s/w%d" % (TMP, os.getpid())
    os.makedirs(d, exist_ok=True)
    return d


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
LEN = {0xC4: ">B", 0xC5: ">H", 0xC6: ">I", 0xD9: ">B", 0xDA: ">H", 0xDB: ">I", 0xDC: ">H", 0xDD: ">I", 0xDE: ">H", 0xDF: ">I", 0xC7: ">B", 0xC8: ">H", 0xC9: ">I"}


def unpack(b, i):
    """Return (value, next index). IndexError or struct.error means that more bytes are needed."""
    t = b[i]; i += 1
    if t < 0x80: return t, i
    if t >= 0xE0: return t - 256, i
    if t in (0xC0, 0xC2, 0xC3): return {0xC0: None, 0xC2: False, 0xC3: True}[t], i
    if t in NUM:
        n = struct.calcsize(NUM[t]); return struct.unpack_from(NUM[t], b, i)[0], i + n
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


class Rpc:
    def __init__(self, rfd, wfd):
        self.r, self.w, self.buf, self.n, self.replies, self.notes = rfd, wfd, b"", 0, {}, []

    def send(self, *calls):
        """Write all calls in one go. Return their ids."""
        out, ids = b"", []
        for method, *args in calls:
            self.n += 1; ids.append(self.n); out += pack([0, self.n, method, args])
        while out: out = out[os.write(self.w, out):]
        return ids

    def pump(self, wait):
        if select.select([self.r], [], [], max(0, wait))[0]:
            d = os.read(self.r, 1 << 20)
            if not d: raise EOFError("nvim is gone")
            self.buf += d
            while self.buf:
                try: m, i = unpack(self.buf, 0)
                except (IndexError, struct.error): break
                self.buf = self.buf[i:]
                if m[0] == 1: self.replies[m[1]] = m
                else: self.notes.append([m[1], *m[2][:1]] if m[1] != "safe" else ["safe", m[2]])

    def get(self, i, limit=LIMIT):
        end = time.time() + limit
        while i not in self.replies:
            if time.time() > end: raise Timeout
            self.pump(end - time.time())
        m = self.replies.pop(i)
        if m[2]: raise RuntimeError(m[2])
        return m[3]

    def call(self, *c, limit=LIMIT): return self.get(self.send(c)[0], limit)
    def lua(self, code, *a, limit=LIMIT): return self.call("nvim_exec_lua", code, list(a), limit=limit)


READ = r"""
local f, s = vim.fn, {regs = {}, marks = {}}
local function pos(p) local q = f.getpos(p) return {q[2], q[3], q[4]} end
s.text = vim.api.nvim_buf_get_lines(0, 0, -1, true)
s.mode = vim.api.nvim_get_mode().mode
local c = f.getcurpos() s.cursor = {c[2], c[3], c[4], c[5]}
s.vstart = pos('v')
for r in ('"0123456789-abcdefghijklmnopqrstuvwxyz./:'):gmatch('.') do
  local i = f.getreginfo(r)
  if i.regcontents then s.regs[r] = {i.regtype, i.regcontents} end
end
s.unnamed = f.getreginfo('"').points_to or ''
for m in ("abcdefghijklmnopqrstuvwxyz[]<>^.'"):gmatch('.') do
  local p = pos("'" .. m) if p[1] > 0 then s.marks[m] = p end
end
s.vmode = f.visualmode()
s.recording = f.reg_recording()
return s
"""
# Not in the gate's list. Kept apart so that leaks there are seen as well.
EXTRA = r"""
local f = vim.fn
local function jl(x) local o = {} for i, j in ipairs(x[1]) do o[i] = {j.lnum, j.col} end return {o, x[2]} end
return {jumps = jl(f.getjumplist()), changes = jl(f.getchangelist()), charsearch = f.getcharsearch(),
  sforward = vim.v.searchforward, hl = vim.v.hlsearch, histcmd = f.histget(':', -1), histpat = f.histget('/', -1)}
"""
WALK = r"""
local f, out = vim.fn, {}
local function go(key)
  for _ = 1, 1000 do
    local before = f.undotree().seq_cur
    vim.cmd('silent! normal! ' .. key)
    if f.undotree().seq_cur == before then return end
    local c = f.getcurpos()
    out[#out + 1] = {key == 'u' and 'u' or 'r', vim.api.nvim_buf_get_lines(0, 0, -1, true), c[2], c[3], c[4]}
  end
end
go('u') go('\18')
return out
"""


# Neovim pauses up to 4 seconds after an error so that a person can read it, and in a terminal it stops at "Press ENTER" after several.
# These options remove the prompt and nearly all pauses. A pause of 1 second is left after an error while a macro is recorded.
QUIET = "set noshowmode cmdheight=3 messagesopt=wait:0,history:500 | "
# Where the jump mark starts on an indented first line depends on whether a terminal is attached, so every route sets it.
START = "call cursor(1, 1) | call setpos(\"''\", [0, 1, 1, 0])"
# Tells the driver about each key that is taken and each time nvim is about to wait. The built-in mappings of two and more keys (gc, gra, ]d and so on) go away: they are
# not in version 1, and with them a g or ] is not taken until the next key or a second has passed.
WATCH = r"""
local ch = ...
taken = 0
for _, m in ipairs(vim.fn.maplist()) do
  if vim.fn.strchars(m.lhs) > 1 and not m.lhs:match('^<[^<>]+>$') then
    pcall(vim.keymap.del, m.mode == ' ' and {'n', 'x', 'o'} or vim.split(m.mode, ''), m.lhs)
  end
end
vim.on_key(function(_, typed) if typed ~= '' then taken = taken + 1 vim.rpcnotify(ch, 'key', taken) end end)
vim.api.nvim_create_autocmd('SafeState', {callback = function() vim.rpcnotify(ch, 'safe', taken, vim.api.nvim_get_mode().mode) end})
"""


def tokens(keys): return re.findall(r"<[^>]+>|.", keys, re.S)


RAW = {"<lt>": "<", "<Space>": " ", "<Esc>": "\x1b", "<CR>": "\r", "<Tab>": "\t", "<BS>": "\x7f", "<Del>": "\x1b[3~", "<Left>": "\x1b[D",
       "<Right>": "\x1b[C", "<Up>": "\x1b[A", "<Down>": "\x1b[B", "<Home>": "\x1b[H", "<End>": "\x1b[F"}


def raw(tok):
    """The bytes a terminal sends for one key."""
    if tok in RAW: return RAW[tok]
    if tok.startswith("<C-"): return chr(ord(tok[3].upper()) & 31)
    return tok


def cancel_and_walk(rpc, blocked, extra):
    s = {"pending": blocked}
    if blocked:
        # No wait survives an Escape, so the read behind it is always answered and is itself the barrier.
        rpc.send(("nvim_input", "<Esc>"))
    s.update(rpc.lua(READ))
    if extra: s["extra"] = rpc.lua(EXTRA)
    rpc.send(("nvim_input", "<C-\\><C-n>"))
    s["undo"] = rpc.lua(WALK, limit=30)
    return s


def settle(rpc, keys, limit=LIMIT):
    """The barrier. The answer to nvim_input must be here before nvim_get_mode is sent: see the result page."""
    took = rpc.call("nvim_input", keys, limit=limit)
    if took != len(keys.encode()): raise RuntimeError("nvim took %d of %d bytes" % (took, len(keys.encode())))
    return rpc.call("nvim_get_mode", limit=limit)["blocking"]


def put_text(d, text):
    with open(d + "/text", "w") as f: f.write("".join(l + "\n" for l in text))
    return d + "/text"


class Embedded:
    """nvim --embed --headless on two pipes."""
    def __init__(self, text=None):
        self.d = workdir()
        args = [put_text(self.d, text)] if text is not None else []
        self.p = subprocess.Popen([NVIM, "--embed", "--headless", *FLAGS, *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.DEVNULL, env=env(self.d), cwd=self.d)
        self.rpc = Rpc(self.p.stdout.fileno(), self.p.stdin.fileno())

    def close(self):
        self.p.kill(); self.p.wait(); self.p.stdin.close(); self.p.stdout.close()


def fresh(text, extra, ask, options=QUIET):
    """One process for one case. ask() types the keys and says whether the editor is blocked."""
    n = Embedded(text)
    # Starting is not part of the case, and a busy machine once took more than 5 seconds for it.
    n.rpc.call("nvim_command", options + START, limit=60)
    watch(n.rpc)
    try: return cancel_and_walk(n.rpc, ask(n.rpc), extra)
    except Timeout: return {"timeout": True}
    except EOFError: return {"gone": True}
    finally: n.close()


def burst_case(text, keys, extra=False):
    """All keys in one nvim_input. Neovim sees that more keys wait, and takes some of them together."""
    return fresh(text, extra, lambda rpc: settle(rpc, keys))


def watch(rpc):
    rpc.lua(WATCH, rpc.call("nvim_get_chan_info", 0)["id"]); zero(rpc)


def zero(rpc):
    """Start counting keys anew."""
    rpc.lua("taken = 0"); rpc.keys = rpc.took = 0; rpc.safe = (0, "n"); rpc.notes.clear()


def idle(rpc, tok, tty=None, limit=LIMIT):
    """Wait until nvim has dealt with the key tok and waits for the next one, and disturb it as little as possible.

    SafeState comes just before nvim waits, and not while a macro plays. It carries the number of keys taken, so an old one cannot be
    mistaken. It does not come in the middle of a command. nvim_get_mode then gives an exact answer, but if nvim is not blocked it counts
    as an event between two keys, and in Insert mode after a cursor key that changes the text. So in Insert mode there is no hurry to ask."""
    typing = rpc.safe[1][0] in "iR" and rpc.safe[0] == rpc.keys and tok not in ("<C-o>", "<C-r>", "<C-v>", "<C-k>", "<C-g>")
    rpc.keys += 1
    start = time.time(); ask = start + (2.5 if typing else 0.01)
    while time.time() < start + limit:
        safe = [n[1] for n in rpc.notes if n[0] == "safe"]
        if safe: rpc.safe = safe[-1]
        taken = max([n[1] for n in rpc.notes if n[0] == "key"], default=0)
        if taken: rpc.took = taken
        rpc.notes = [n for n in rpc.notes if n[0] == "focus"]
        if rpc.safe[0] == rpc.keys: return False
        # A key on its way through a terminal can be overtaken. It has 1.5 seconds, since a mapping can hold it back without a sign.
        held = tty and rpc.took < rpc.keys and time.time() < start + 1.5
        if time.time() >= ask and not held: return ask_mode(rpc, tty or (lambda: None), limit)
        if tty: tty()
        rpc.pump(0.02 if tty else max(0.001, ask - time.time()))
    raise Timeout


def type_keys(rpc, keys):
    """One key at a time, as when a person types and waits for the editor."""
    for t in tokens(keys):
        # Control keys go in as control bytes. "<C-w>" would work too, but a recording keeps it in another spelling.
        k = raw(t) if t.startswith("<C-") else t
        if rpc.call("nvim_input", k) != len(k.encode()): raise RuntimeError("nvim did not take all of " + k)
        idle(rpc, t)
    return rpc.call("nvim_get_mode")["blocking"]


def rpc_case(text, keys, extra=False, options=QUIET): return fresh(text, extra, lambda rpc: type_keys(rpc, keys), options)


def normal_case(text, keys, extra=False, silent="silent! "):
    """The trap: the same keys through :normal! With silent! an error does not drop the rest of the keys."""
    def ask(rpc):
        rpc.lua("pcall(vim.cmd, '" + silent + "normal! ' .. vim.api.nvim_replace_termcodes(..., true, true, true))", keys)
        return False
    return fresh(text, extra, ask)


ESC_GAP = 0.12  # the terminal side of nvim waits 50 ms (ttimeoutlen) before a lone Escape is an Escape


def pty_case(text, keys, extra=False, esc_gap=ESC_GAP, key_gap=0.003, paced=True, options=QUIET):
    """nvim in a real 80x24 terminal. Keys go in as terminal bytes; state comes back over a socket.
    paced: wait until nvim has taken each key. Otherwise the keys come at a fixed pace and nothing asks in between."""
    d = workdir(); sock = "./s"  # relative, since macOS allows 104 bytes for a socket path
    os.chdir(d)
    if os.path.exists(sock): os.remove(sock)
    f = put_text(d, text)
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
    pid = os.fork()
    if pid == 0:
        try:
            os.close(master); os.login_tty(slave); os.chdir(d)
            os.execve(NVIM, [NVIM, *FLAGS, "--listen", sock, f], env(d))
        finally: os._exit(127)
    os.close(slave)

    def drain():
        try:
            while select.select([master], [], [], 0)[0]: os.read(master, 65536)
        except OSError: pass

    conn, server = socket.socket(socket.AF_UNIX), None
    try:
        end = time.time() + 20
        while True:
            drain()
            try: conn.connect(sock); break
            except OSError:
                if time.time() > end: raise Timeout
                time.sleep(0.01)
        rpc = Rpc(conn.fileno(), conn.fileno())
        server = rpc.call("nvim_eval", "getpid()")
        while not rpc.call("nvim_list_uis"): drain(); time.sleep(0.01)
        # Focus events travel through the terminal behind the keys, so the last one says that all keys have arrived.
        rpc.lua("""local ch = ...
          vim.api.nvim_create_autocmd('FocusGained', {callback = function() vim.rpcnotify(ch, 'focus') end})""", rpc.call("nvim_get_chan_info", 0)["id"])
        rpc.call("nvim_command", options + START)
        if paced: watch(rpc)
        os.write(master, b"\x1b[I")
        wait_focus(rpc, drain, 20)
        for t in tokens(keys):
            os.write(master, raw(t).encode()); drain()
            if paced: idle(rpc, t, drain)
            else: time.sleep(esc_gap if t == "<Esc>" else key_gap)
        os.write(master, b"\x1b[I")
        return cancel_and_walk(rpc, wait_focus(rpc, drain, 30), extra)
    except Timeout: return {"timeout": True}
    except (EOFError, ConnectionError): return {"gone": True}
    finally:
        conn.close()
        for p in (server, pid):
            if p:
                try: os.kill(p, signal.SIGKILL)
                except ProcessLookupError: pass
        os.waitpid(pid, 0); os.close(master)


def ask_mode(rpc, drain, limit):
    i, end = rpc.send(("nvim_get_mode",))[0], time.time() + limit
    while i not in rpc.replies:
        if time.time() > end: raise Timeout
        drain(); rpc.pump(0.02)
    return rpc.replies.pop(i)[3]["blocking"]


def wait_focus(rpc, drain, limit):
    """False when the focus event is handled. True when the editor stays blocked for longer than the pause after an error (up to 4 s)."""
    end = time.time() + limit; since = None
    while time.time() < end:
        drain()
        rpc.pump(0.01)
        if any(n[0] == "focus" for n in rpc.notes):
            rpc.notes.clear(); return False
        if ask_mode(rpc, drain, limit):
            since = since or time.time()
            if time.time() - since > 4.5: return True
        else: since = None
    raise Timeout


# What no command can clear is set to a known value instead, by typing on a scratch buffer: the last change, insert, substitute,
# command line, macro and visual size.
PRIME = "qaq@a:s/x/x/<CR>vdix<Esc>"
RESET = r"""
local file, full = ...
local f = vim.fn
if full then
  for r in ('0123456789-abcdefghijklmnopqrstuvwxyz"'):gmatch('.') do f.setreg(r, '', 'v') f.setreg(r, {}, 'v') end  -- an emptied register still remembers that it was linewise
  f.setreg('/', '')
  vim.v.searchforward = 1
  f.setcharsearch({char = '', forward = 1, ['until'] = 1})
  f.histdel(':') f.histdel('/')
end
vim.cmd('silent! %bwipeout!')
vim.cmd('silent edit ' .. file)
if full then vim.cmd('clearjumps') f.visualmode(1) end
"""


class Shared:
    """One process for many cases. full=False only loads a new buffer; full=True also runs the whole recipe; prime also types PRIME."""
    def __init__(self, full=True, prime=False): self.full, self.prime = full, prime; self.start()

    def start(self):
        self.n = Embedded(); self.n.rpc.call("nvim_command", QUIET, limit=60); watch(self.n.rpc)

    def case(self, text, keys, extra=False):
        rpc = self.n.rpc
        try:
            if self.prime:
                rpc.lua(RESET, put_text(self.n.d, ["xxx"]), True); zero(rpc); type_keys(rpc, PRIME)
            rpc.lua(RESET, put_text(self.n.d, text), self.full)
            rpc.call("nvim_command", START); zero(rpc)
            s = cancel_and_walk(rpc, type_keys(rpc, keys), extra)
            if s["recording"]: settle(rpc, "q")
            # Neovim refuses :edit in the command-line window, so the reset cannot start from there.
            if rpc.call("nvim_eval", "getcmdwintype()"): self.close(); self.start()
            return s
        except (Timeout, EOFError) as e:
            self.n.close(); self.start()
            return {"timeout": True} if isinstance(e, Timeout) else {"gone": True}

    def close(self): self.n.close()


def diff(a, b):
    """Names of the parts that differ."""
    out = []
    for k in sorted(set(a) | set(b)):
        x, y = a.get(k), b.get(k)
        if x == y: continue
        # An empty Lua table arrives as a list.
        x, y = x or {}, y or {}
        if k in ("regs", "marks", "extra"): out += [k + ":" + j for j in sorted(set(x) | set(y)) if dict(x).get(j) != dict(y).get(j)]
        else: out.append(k)
    return out
