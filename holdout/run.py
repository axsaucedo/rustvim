#!/usr/bin/env python3
"""Run holdout checks against the engine, or with --reference against a live Neovim.

Usage: run.py [--engine PATH | --reference] FILE...
"""
import argparse, collections, json, os, re, select, signal, subprocess, sys, tempfile, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OPTIONS = ROOT + '/check/options.vim'
WAIT = 30
WHOLE = 90  # seconds for a whole check, since a program can answer each read in time and still never end
NAMED = set('Esc CR BS Del Tab Space lt Up Down Left Right Home End Insert S-Left S-Right '
            'C-Left C-Right C-Home C-End NL C-@ C-[ C-] C-^ C-_'.split()) | {'C-' + c for c in 'abcdefghijklmnopqrstuvwxyz'}


class Broken(Exception):
    """The program under test hung, died or answered with something the protocol does not know."""


def split_keys(keys):
    out = re.findall(r'<C-[@\[\]^_]>|<[A-Za-z][A-Za-z-]*>|.', keys, re.S)
    bad = [k for k in out if (len(k) > 1 and k[1:-1] not in NAMED) or k in '<\n']
    if bad:
        sys.exit('not a key in check/PROTOCOL.md: %r in %r' % (bad, keys))
    return ['<Space>' if k == ' ' else k for k in out]


def late(*_):
    raise Broken('no end after %d s for the whole check' % WHOLE)


class Pipe:
    """A child that is read with a limit, so that a hang is a failure and not a wait."""

    def start(self, cmd, **more):
        self.job = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, **more)
        self.buf = b''

    def send(self, data):
        try:
            self.job.stdin.write(data)
            self.job.stdin.flush()
        except OSError:
            raise Broken('it ended')

    def more(self):
        if not select.select([self.job.stdout], [], [], WAIT)[0]:
            raise Broken('no answer in %d s' % WAIT)
        data = os.read(self.job.stdout.fileno(), 1 << 16)
        if not data:
            raise Broken('it ended')
        self.buf += data

    def stop(self):
        if self.job:
            self.job.kill()
            self.job.wait()
            self.job.stdout.close()
            try:
                self.job.stdin.close()  # it may still hold keys that nobody will read
            except OSError:
                pass
            self.job = None


def escape(text):
    out = b''
    for b in text.encode('utf-8', 'surrogateescape'):
        out += b'\\\\' if b == 92 else b'\\n' if b == 10 else b'\\x%02x' % b if b < 32 or b == 127 else bytes([b])
    return out


def unescape(data):
    def one(m):
        s = m.group()
        return b'\\' if s == b'\\\\' else b'\n' if s == b'\\n' else bytes([int(s[2:], 16)])
    return re.sub(rb'\\\\|\\n|\\x[0-9a-fA-F]{2}', one, data).decode('utf-8', 'surrogateescape')


class Engine(Pipe):
    job = None

    def __init__(self, path):
        self.path = path

    def open(self, text):
        if not self.job:
            self.start([self.path])
        self.send(b'text ' + escape(text) + b'\n')

    def type(self, keys):
        self.send(b''.join(b'key ' + k.encode() + b'\n' for k in keys))

    def state(self):
        self.send(b'state\n')
        got = {'reg': {}, 'mark': {}}
        while True:
            while b'\n' not in self.buf:
                self.more()
            line, self.buf = self.buf.split(b'\n', 1)
            name, _, value = line.partition(b' ')
            name = name.decode()
            if name == 'end':
                return got
            if name == 'error':
                raise Broken(line.decode('utf-8', 'replace'))
            if name in ('reg', 'mark'):
                which, _, value = value.partition(b' ')
                which = which.decode()
                if name == 'reg':
                    kind, _, value = value.partition(b' ')
                    got['reg'][which] = [kind.decode(), unescape(value)]
                else:
                    got['mark'][which] = [int(n) for n in value.split()]
            elif name == 'cursor':
                got[name] = [int(n) for n in value.split()]
            elif name == 'pending':
                got[name] = int(value)
            else:
                got[name] = unescape(value)


# --- Neovim, over its own RPC. Only the parts of msgpack that it sends are here.

def pack(v):
    if isinstance(v, int):
        return b'\xce' + v.to_bytes(4, 'big')
    if isinstance(v, str):
        v = v.encode()
        return b'\xdb' + len(v).to_bytes(4, 'big') + v
    if isinstance(v, dict):
        return b'\x80'
    return b'\xdc' + len(v).to_bytes(2, 'big') + b''.join(map(pack, v))


def unpack(b, i):
    """The value at i and the place after it. IndexError means that more bytes are needed."""
    def take(n):
        nonlocal i
        if i + n > len(b):
            raise IndexError
        i += n
        return b[i - n:i]

    def num(n, signed=False):
        return int.from_bytes(take(n), 'big', signed=signed)

    def many(n):
        nonlocal i
        out = []
        for _ in range(n):
            v, i = unpack(b, i)
            out.append(v)
        return out
    t = num(1)
    if t < 0x80:
        return t, i
    if t >= 0xe0:
        return t - 256, i
    if t < 0x90:
        return many(2 * (t & 15)), i
    if t < 0xa0:
        return many(t & 15), i
    if t < 0xc0:
        return take(t & 31).decode('utf-8', 'surrogateescape'), i
    if t in (0xc0, 0xc2, 0xc3):
        return {0xc0: None, 0xc2: False, 0xc3: True}[t], i
    if t in (0xca, 0xcb):
        return take(4 if t == 0xca else 8), i
    if 0xcc <= t <= 0xcf:
        return num(1 << (t - 0xcc)), i
    if 0xd0 <= t <= 0xd3:
        return num(1 << (t - 0xd0), True), i
    if 0xd4 <= t <= 0xd8:
        return take(1 + (1 << (t - 0xd4))), i
    if 0xc7 <= t <= 0xc9:
        return take(num(1 << (t - 0xc7)) + 1), i
    if t in (0xd9, 0xda, 0xdb):
        return take(num(1 << (t - 0xd9))).decode('utf-8', 'surrogateescape'), i
    if t in (0xc4, 0xc5, 0xc6):
        return take(num(1 << (t - 0xc4))), i
    return many(num(2 if t in (0xdc, 0xde) else 4) * (2 if t >= 0xde else 1)), i


# on_key counts the keys that were read, and SafeState comes when Neovim has done all of them and waits, so not while a macro plays.
# The built-in mappings of two and more keys are not in version 1, and with them Neovim holds a g or [ until the next key.
SETUP = """
local n = 0
vim.on_key(function(_, typed) if typed and typed ~= '' then n = n + 1 vim.rpcnotify(1, 'read', n) end end)
vim.api.nvim_create_autocmd('SafeState', { callback = function() vim.rpcnotify(1, 'safe', n, vim.api.nvim_get_mode().mode) end })
for _, m in ipairs(vim.fn.maplist()) do
  if vim.fn.strchars(m.lhs) > 1 and not m.lhs:match('^<[^<>]+>$') then
    pcall(vim.keymap.del, m.mode == ' ' and { 'n', 'x', 'o' } or vim.split(m.mode, ''), m.lhs)
  end
end
"""
# More room for messages and no pause after them, so that no prompt eats a key.
QUIET = 'set cmdheight=3 messagesopt=wait:0,history:500 noshowmode'
STATE = r"""
local s = { reg = vim.empty_dict(), mark = vim.empty_dict() }
local mode = vim.fn.mode()
if mode == 'v' or mode == 'V' or mode == '\22' then
  local a, b = vim.fn.getpos('v'), vim.fn.getpos('.')
  s.visual = ('%s %d %d %d %d'):format(mode:gsub('\22', '^V'), a[2], a[3] - 1, b[2], b[3] - 1)
end
if vim.fn.reg_recording() ~= '' then s.recording = vim.fn.reg_recording() end
if vim.fn.getcmdtype() ~= '' then s.cmdline = vim.fn.getcmdtype() .. vim.fn.getcmdline() end
local lines = vim.api.nvim_buf_get_lines(0, 0, -1, true)
s.text = table.concat(lines, '\n') .. (vim.bo.endofline and '\n' or '')
-- An empty buffer and a buffer with one empty line look the same but save differently. Only the byte count tells them apart.
if vim.fn.wordcount().bytes == 0 then s.text = '' end
local c = vim.fn.getpos('.')
s.cursor = { c[2], c[3] - 1 }
for r in ('"0123456789-abcdefghijklmnopqrstuvwxyz./:'):gmatch('.') do
  local kind = vim.fn.getregtype(r)
  if vim.fn.getreg(r) ~= '' then s.reg[r] = { (kind:gsub('\22', '^V')), vim.fn.getreg(r, 1) } end
end
for m in ('abcdefghijklmnopqrstuvwxyz[]<>^.\''):gmatch('.') do
  local p = vim.fn.getpos("'" .. m)
  if p[2] > 0 then s.mark[m] = { p[2], p[3] - 1 } end
end
return vim.json.encode(s)
"""


class Neovim(Pipe):
    """A new process for each check, one at a time, so that nothing can be left from the check before."""
    job = None

    def __init__(self):
        os.makedirs(ROOT + '/tmp/home', exist_ok=True)
        self.dir = tempfile.TemporaryDirectory(dir=ROOT + '/tmp')
        home = ROOT + '/tmp/home'
        self.env = dict(PATH='/usr/bin:/bin', LC_ALL='en_US.UTF-8', TERM='dumb', HOME=home,
                        **{'XDG_%s_HOME' % n: home + '/' + n for n in ('CONFIG', 'DATA', 'STATE', 'CACHE')})

    def open(self, text):
        self.stop()
        # The text comes from a file, since U remembers what a buffer held before it was filled by a call.
        with open(self.dir.name + '/text', 'w', newline='') as f:
            f.write(text or '')
        if text is None:  # a file that does not exist yet
            os.unlink(f.name)
        # The options come before the file. After it, "set endofline" would hide that the final newline is missing.
        self.start(['/opt/homebrew/bin/nvim', '--embed', '-u', 'NONE', '-i', 'NONE', '-n', '--cmd', 'set shell=/usr/bin/false',
                    '--cmd', 'source ' + OPTIONS, '--cmd', QUIET, 'text'], cwd=self.dir.name, env=self.env)
        self.read = self.safe = self.ids = 0
        self.mode, self.last, self.text, self.typed, self.stale = 'n', '', text, [], False
        self.call('nvim_ui_attach', 80, 24, {})
        self.call('nvim_exec_lua', SETUP, [])

    def next(self):
        while True:
            try:
                msg, end = unpack(self.buf, 0)
                self.buf = self.buf[end:]
                break
            except IndexError:
                self.more()
        if msg[0] == 2 and msg[1] == 'read':
            self.read = msg[2][0]
        elif msg[0] == 2 and msg[1] == 'safe':
            self.safe, self.mode = msg[2]
        return msg

    def call(self, name, *args):
        self.ids += 1
        self.send(pack([0, self.ids, name, list(args)]))
        while True:
            msg = self.next()
            if msg[0] == 1 and msg[1] == self.ids:
                if msg[2]:
                    raise Broken('%s: %s' % (name, msg[2]))
                return msg[3]

    def type(self, keys):
        # A question between two keys of an insert or a selection can change what follows, so the check starts again without it.
        if self.stale:
            before = self.typed
            self.open(self.text)
            self.type(before)
        self.typed = self.typed + keys
        for k in keys:
            self.key(k)

    def key(self, k):
        inserting, last, self.last = self.mode[0] in 'iR' and self.safe == self.read, self.last, k
        need = self.read + 1
        # A macro keeps a control key that is sent by name in another spelling than a typed one.
        self.call('nvim_input', chr(ord(k[3].upper()) & 31) if re.fullmatch('<C-[a-z]>', k) else k)
        start = time.time()
        ask = start + (2 if inserting and k not in ('<C-o>', '<C-v>', '<C-q>', '<C-r>', '<C-g>') else 0.01)
        while self.safe < need:
            if time.time() < ask:
                if self.buf or select.select([self.job.stdout], [], [], ask - time.time())[0]:
                    self.next()
                continue
            # There is no SafeState in the middle of a command: before a waited key, after an operator, a register or CTRL-O.
            mode, blocking = self.call('nvim_get_mode')[1::2]
            # The mapping of a visual @ reads the register by itself, and on_key hears nothing of the @ before that.
            half = self.read >= need and last != '@' and (mode[:2] in ('no', 'ni') or last == '"') or k == '@' and mode == 'V'
            if blocking or half or self.read >= need and time.time() > start + 2:
                self.mode = mode
                break
            ask = time.time() + 0.02

    def state(self):
        info = self.call('nvim_get_mode')
        info = dict(zip(info[::2], info[1::2]))
        # While it waits inside a command Neovim answers no other question.
        got = {} if info['blocking'] else json.loads(self.call('nvim_exec_lua', STATE, []))
        self.stale = info['mode'] != 'n' or bool(info['blocking'])
        got.update(mode=info['mode'].replace('\x16', '^V'), pending=int(info['blocking']))
        return got


def compare(want, got):
    out = []
    for name, value in want.items():
        if name == 'keys':
            continue
        pairs = [(name, value, got.get(name))]
        if name in ('reg', 'mark'):
            pairs = [(name + ' ' + k, v, got.get(name, {}).get(k)) for k, v in value.items()]
        out += ['%s expected %s got %s' % (n, json.dumps(a, ensure_ascii=False), json.dumps(b, ensure_ascii=False))
                for n, a, b in pairs if a != b]
    return out


def run(check, program):
    """The first step that goes wrong, in words, or nothing."""
    n, step = 0, {'keys': 'the start'}
    signal.signal(signal.SIGALRM, late)
    signal.alarm(WHOLE)
    try:
        program.open(check['text'])
        for n, step in enumerate(check['steps'], 1):
            program.type(split_keys(step['keys']))
            wrong = compare(step, program.state())
            if wrong:
                break
        else:
            return
    except Broken as e:
        program.stop()
        wrong = [str(e)]
    finally:
        signal.alarm(0)
    return 'step %d after %s: %s' % (n, step['keys'], '; '.join(wrong))


def main():
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument('files', nargs='+')
    args.add_argument('--engine', default=ROOT + '/target/release/replay', help='path of the replay program')
    args.add_argument('--brief', action='store_true', help='only the counts, so that a builder does not learn the checks')
    args.add_argument('--reference', action='store_true', help='ask Neovim instead of the engine')
    args = args.parse_args()
    sys.stdout.reconfigure(errors='backslashreplace')  # a byte that is not UTF-8 can be in what is printed
    if not args.reference and not os.access(args.engine, os.X_OK):
        sys.exit('no replay program at ' + args.engine)
    program = Neovim() if args.reference else Engine(args.engine)
    count = collections.defaultdict(lambda: [0, 0])
    try:
        for path in args.files:
            with open(path) as f:
                checks = json.load(f)
            if not checks:
                sys.exit('no check in ' + path)
            for check in checks:
                wrong = run(check, program)
                count[check['intent']][bool(wrong)] += 1
                if wrong and not args.brief:
                    print('FAIL %d %s [%s] %s' % (check['intent'], check['name'], check['source'], wrong), flush=True)
    finally:
        program.stop()
    for intent, (good, bad) in sorted(count.items()):
        print('intent %-2d passed %3d failed %3d' % (intent, good, bad))
    good, bad = (sum(c[i] for c in count.values()) for i in (0, 1))
    print('all       passed %3d failed %3d' % (good, bad))
    sys.exit(bool(bad))


if __name__ == '__main__':
    main()
