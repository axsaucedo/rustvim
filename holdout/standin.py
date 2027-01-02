#!/usr/bin/env python3
"""The contract in adrs/terminal.md over a headless Neovim, only to show that the checks in tui.py can pass. FAULT names one planted fault, to show that they can fail."""
import codecs, fcntl, json, os, select, signal, struct, sys, termios, time, tty

import run
import tui
from tui import AMBER, BLUE, BRIGHT, GREEN, GROUND, NEON, NEON_GROUND, PINK, PURPLE, RED, SELECTED

FAULT = os.environ.get('FAULT', '')
USAGE = 'usage: rustvim FILE'
BOM = '\N{ZERO WIDTH NO-BREAK SPACE}'
NO_COLOR, PANE = os.environ.get('NO_COLOR'), 'PH_PANE' in os.environ
WORDS = {'n': 'NORMAL', 'i': 'INSERT', 'R': 'REPLACE', 'v': 'VISUAL', 'V': 'V-LINE', '\x16': 'V-BLOCK', 'c': 'COMMAND'}
ARROWS = {'\x1b[A': '<Up>', '\x1b[B': '<Down>', '\x1b[C': '<Right>', '\x1b[D': '<Left>'}
NAMES = {'\r': '<CR>', '\x1b': '<Esc>', '\x7f': '<BS>', '\t': '<Tab>', ' ': '<Space>', '<': '<lt>'}


def read(path):
    try:
        with open(path, 'rb') as f:
            return f.read()
    except FileNotFoundError:
        return None


def full(text):
    """The text with its final newline."""
    return text + '\n' if text and not text.endswith('\n') and FAULT != 'nofix' else text


def raw(text):
    """The bytes of a text from Neovim. A recorded macro can have some that are no UTF-8."""
    return text.encode('utf-8', 'surrogateescape')


def cells(line):
    """As in tui.py, and a byte that is no UTF-8 as Neovim shows it."""
    return tui.cells(''.join('<%02x>' % (ord(c) - 0xdc00) if '\udc80' <= c <= '\udcff' else c for c in line))


def style(fg=None, bg=None, chosen=False):
    if NO_COLOR and FAULT != 'nocolor':
        return '\x1b[0;7m' if chosen and FAULT != 'noreverse' else '\x1b[0;1m' if chosen else '\x1b[0m'
    return '\x1b[0' + (';38;2;%d;%d;%d' % fg if fg else '') + (';48;2;%d;%d;%d' % bg if bg else '') + 'm'


args = sys.argv[1:]
if args == ['--help']:
    sys.exit(print('\x1b[1m' * (FAULT == 'help-colour') + USAGE))
if len(args) != 1 or not os.isatty(1):
    print(USAGE)
    sys.exit(2)
path = args[0]
try:
    seen = read(path)
    text = (seen or b'').decode('latin1' if FAULT == 'latin1' else 'utf-8')
except (OSError, UnicodeDecodeError) as e:
    print('rustvim: %s' % (e.strerror if isinstance(e, OSError) else 'not UTF-8'))
    sys.exit(1)
seen_stat = os.stat(path) if seen is not None else None
bom = text.startswith(BOM) and FAULT != 'bom'
text = text[bom:]
crlf = '\n' in text and all(line.endswith('\r') for line in text.split('\n')[:-1]) and FAULT != 'crlf'
text = text.replace('\r\n', '\n') if crlf else text
clean = full(text)
engine = run.Neovim()
engine.open(text)
if FAULT == 'indent':
    engine.type(['0'])
before = termios.tcgetattr(0)
top = left = 0
message, colour, pending, state, last = '', RED, '', {}, None
moved, old, new = 0, None, None  # the motion of the mode's piece: when it began, from what and to what


def leave(code=0):
    os.write(1, b'\x1b[0m\x1b[0 q\x1b[?25h' + b'\x1b[?1049l' * (FAULT != 'alt'))
    if FAULT != 'raw':
        termios.tcsetattr(0, termios.TCSADRAIN, before)
    end(code)


def end(code):
    engine.stop()
    engine.dir.cleanup()
    os._exit(code)


for number in (signal.SIGTERM, signal.SIGHUP):
    signal.signal(number, lambda *_: end(1) if FAULT == 'sigterm' else leave(1))
wake, waker = os.pipe()
os.set_blocking(waker, False)
signal.signal(signal.SIGWINCH, lambda *_: os.write(waker, b'w'))
tty.setraw(0)
os.write(1, b'\x1b[?1049h')


def ask():
    info = engine.call('nvim_get_mode')
    info = dict(zip(info[::2], info[1::2]))
    if not info['blocking']:  # while Neovim waits inside a command it answers nothing else, and nothing else has changed
        state.clear()
        state.update(json.loads(engine.call('nvim_exec_lua', run.STATE, [])))
    state.update(mode=info['mode'], blocking=info['blocking'])


def dirty():
    return full(state['text']) != clean


def chosen(lines):
    """A question for a cell of the text, by line and column: is it in the selection?"""
    if not state.get('visual'):
        return lambda y, x: False
    kind, *n = state['visual'].split()
    l1, c1, l2, c2 = map(int, n)

    def span(line, byte):
        b = raw(lines[line])
        start = len(cells(b[:byte].decode('utf-8', 'surrogateescape')))
        return start, start + max(1, len(cells(b[byte:].decode('utf-8', 'surrogateescape')[:1])))
    a, b = (l1 - 1,) + span(l1 - 1, c1), (l2 - 1,) + span(l2 - 1, c2)
    a, b = sorted([a, b])
    if kind == '^V':
        return lambda y, x: a[0] <= y <= b[0] and min(a[1], b[1]) <= x < max(a[2], b[2])
    if kind == 'V':
        return lambda y, x: a[0] <= y <= b[0]
    return lambda y, x: a[:2] <= (y, x) < (b[0], b[2])


def draw():
    """Draws all of it if anything changed. True while the piece of the mode still moves."""
    global top, left, last, moved, old, new
    rows, cols = struct.unpack('4H', fcntl.ioctl(0, termios.TIOCGWINSZ, b'\0' * 8))[:2]
    if rows < 1 or cols < 1:
        return False
    lines = state['text'].split('\n')
    if state['text'].endswith('\n'):
        lines.pop()
    line, byte = state['cursor'][0] - 1, state['cursor'][1]
    start, rest = (b.decode('utf-8', 'surrogateescape') for b in (raw(lines[line])[:byte], raw(lines[line])[byte:]))
    mode = state['mode']
    if mode[0] == 'R' and state['blocking'] and FAULT != 'r':
        mode = 'n'
    col = len(cells(start))
    if rest[:1] == '\t' and mode[0] in 'nvV\x16' and FAULT != 'tab':
        col = len(cells(start + '\t')) - 1
    col = byte if FAULT == 'bytecol' else col
    top = min(max(top, line - max(1, rows - 2) + 1), line) if FAULT != 'noscroll' else 0
    left = min(max(left, col - cols + 1), col) if FAULT != 'nosideways' else 0
    out, inside = ['\x1b[?25l'], chosen(lines)

    def row(y, items):
        s, now = '\x1b[%d;1H' % (y + 1), None
        for c, how in items[:cols]:
            s, now = s + (how if how != now else '') + c, how
        out.append(s + '\x1b[0m\x1b[K' * (len(items) < cols))
    select_ground = NEON_GROUND if PANE else SELECTED
    if FAULT == 'selground':
        select_ground = (50, 34, 78)
    for y in range(rows - 2):
        items = []
        if top + y < len(lines):
            every = cells(lines[top + y])
            if FAULT == 'c1':
                every = cells(''.join(c for c in lines[top + y] if not '\x80' <= c < '\xa0'))
            part = every[left:left + cols]
            if part and part[0] == '':
                part[0] = ' '
            if every[left + cols:left + cols + 1] == ['']:
                part[-1] = ' '
            items = [(c, style(BRIGHT, select_ground, True) if inside(top + y, left + x) else style()) for x, c in enumerate(part)]
        row(y, items)
    word = '(INSERT)' if mode == 'niI' and FAULT != 'paren' else WORDS[mode[0]]
    word = 'VISUAL' if FAULT == 'vline' and word == 'V-LINE' else word
    glow = NEON if PANE else {'i': BLUE, 'R': PINK}.get(mode[0], PURPLE)
    glow = (184, 44, 254) if FAULT == 'glow' else glow
    now = time.time()
    if (len(word), glow) != new:
        moved, old, new = now if new and FAULT != 'nomotion' else 0, new or (len(word), glow), (len(word), glow)
    t = min(1, (now - moved) / (0.8 if FAULT == 'slow' else 0.2))
    done = 1 - (1 - t) ** 4
    wide = round(old[0] + done * (new[0] - old[0]))
    shade = tuple(round(a + done * (b - a)) for a, b in zip(old[1], new[1]))
    ground = NEON_GROUND if PANE else GROUND if FAULT != 'ground' else (30, 20, 49)
    name = os.path.basename(path) if FAULT == 'name' else ''.join(cells(os.path.basename(path)))
    recording = ' recording @' + state['recording'] if state.get('recording') else ''
    other = '  %s%s%s %s %d:%d' % (name if FAULT != 'name' else name.replace('\x1b', '?'), ' [+]' * dirty(), recording, pending, line + 1, col + 1)
    if rows > 1:
        row(rows - 2, [(c, style(shade, ground)) for c in ' ' + word.ljust(wide)[:wide]] + [(c, style(BRIGHT, ground)) for c in other.ljust(cols)])
    typing = state.get('cmdline')
    low = typing[-(cols - 1):] if typing and cols > 1 else typing or message
    row(rows - 1, [(c, style(BRIGHT if typing else colour)) for c in cells(low)])
    y, x = (rows - 1, min(cols - 1, len(cells(low)))) if typing else (line - top, col - left)
    shape = {'i': 6, 'R': 4, 'c': 6}.get(mode[0], 2) if FAULT != 'shape' else 2
    out.append('\x1b[%d;%dH\x1b[%d q\x1b[?25h' % (y + 1, x + 1, shape))
    out = ''.join(out)
    if out != last or FAULT == 'idle':
        os.write(1, raw(out))
        last = out
    return t < 1


def say(words, how=RED):
    global message, colour
    message, colour = words, how if FAULT != 'red' or how != RED else (255, 92, 93)


def changed():
    """Whether the file on disk is another than the one that was read or saved."""
    if FAULT == 'clash' or FAULT == 'made' and seen is None:
        return False
    if FAULT == 'stat' and seen is not None:
        now = os.stat(path)
        return (now.st_size, now.st_mtime_ns) != (seen_stat.st_size, seen_stat.st_mtime_ns)
    return read(path) != seen


def save(force=False):
    global clean, seen, seen_stat
    text = full(state['text'])
    data = raw(BOM * bom + (text.replace('\n', '\r\n') if crlf else text))
    try:
        if not force and changed():
            return say('the file changed on disk, :w! saves anyway')
        if FAULT == 'force' and force:
            os.chmod(path, 0o644)
        if FAULT in ('link', 'perm', 'rename'):
            with open(path + '.new', 'wb') as f:
                f.write(data)
            if FAULT != 'perm' and os.path.exists(path):
                os.chmod(path + '.new', os.stat(path).st_mode)
            os.replace(path + '.new', os.path.realpath(path) if FAULT == 'rename' else path)
        else:
            with open(path, 'wb') as f:
                f.write(data)
    except OSError as e:
        return say('not saved: ' + e.strerror)
    clean, seen, seen_stat = text, data, os.stat(path)
    say('saved', GREEN)
    return True


def host(line):
    """A line after : that is not the engine's."""
    if line in ('w', 'w!'):
        save(line == 'w!')
    elif line == 'q' and dirty() and FAULT != 'q':
        say('unsaved changes, :q! drops them', AMBER)
    elif line in ('q', 'q!'):
        leave()
    elif line in ('wq', 'x'):
        if line == 'x' and not dirty() and FAULT != 'x' or save():
            leave()
    else:
        say('not a command: ' + line)


def ended():
    """Neovim has ended by itself, as a macro of :w and :q does. What it wrote into its own file is saved here."""
    code = engine.job.wait(run.WAIT)
    wrote = read(engine.dir.name + '/text').decode('utf-8', 'surrogateescape')
    if code == 0 and wrote != text:
        state['text'] = wrote
        save()
    leave(code)


def key(k):
    global pending
    k = NAMES.get(k, k)
    if len(k) == 1 and k < ' ':
        k = '<C-%s>' % chr(ord(k) + 64).lower()
    if FAULT != 'sticky':
        say('')
    typing = state.get('cmdline')
    engine.stale = False  # a question between two keys can change undo steps, which no check here looks at
    if k == '<CR>' and typing and typing[0] == ':' and not typing[1:].startswith(('s/', '%s/')):
        engine.type(['<Esc>'])
        ask()
        return host(typing[1:])
    try:
        engine.type([k])
        ask()
    except run.Broken:
        return ended()
    if k == '<CR>' and typing:
        say(engine.call('nvim_exec_lua', 'local m = vim.v.errmsg vim.v.errmsg = "" return m', []) or '')
    waits = state['blocking'] or state['mode'].startswith('no') or state['mode'] == 'n' and (k == '"' or pending == '"')
    pending = pending + k if waits else ''


ask()
moving = draw()
decode = codecs.getincrementaldecoder('utf-8')()
while True:
    wait = 0.016 if moving else 0.2 if FAULT == 'idle' else 0.7 if FAULT == 'late' else None
    ready = select.select([0, wake], [], [], wait)[0]
    if FAULT == 'late' and not ready and not moving:
        last = None
    if wake in ready:
        os.read(wake, 99)
    if 0 in ready:
        got = decode.decode(os.read(0, 4096))
        for k in [ARROWS[got]] if got in ARROWS else got:
            key(k)
    moving = draw()
