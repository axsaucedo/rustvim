#!/usr/bin/env python3
"""Run the holdout checks of the terminal program on a real pty, or with --prove check the emulator here against a live Neovim.

Usage: tui.py [--program PATH] [--brief] [--only WORDS] | --prove
"""
import argparse, array, collections, fcntl, json, os, pty, re, select, shutil, signal, socket, struct, subprocess, sys, tempfile, termios, time, unicodedata

import run
from run import ROOT, Broken, pack, split_keys

LIMIT = 6  # seconds for one thing to show on the screen
QUIET = 0.3  # longer than any motion of 200 ms pauses between two frames
MODES = ('NORMAL', 'INSERT', 'REPLACE', 'VISUAL', 'V-LINE', 'V-BLOCK', 'COMMAND')

# --- The look, from .github/adrs/001-modal-editor-core/research/look.md
NEON, NEON_GROUND = (184, 44, 255), (55, 13, 77)
PURPLE, BLUE, PINK, SELECTED = (168, 112, 255), (0, 176, 255), (255, 94, 135), (50, 34, 77)
BRIGHT, NAME, DIM = (230, 230, 230), (176, 176, 186), (150, 150, 150)
AMBER, GREEN = (251, 183, 41), (41, 201, 121)


# --- The terminal

def width(c):
    if unicodedata.category(c) in ('Mn', 'Me', 'Cf'):
        return 0
    return 2 if unicodedata.east_asian_width(c) in 'WF' else 1


Style = collections.namedtuple('Style', 'fg bg attrs')
PLAIN = Style(None, None, frozenset())
SEQUENCE = re.compile(r'\x1b(?:\[([<=>?]?)([0-9;:]*)([ !"$\']?)([@-~])|\](.*?)(?:\x07|\x1b\\)|P(.*?)\x1b\\|([()][0-9A-Z]|[78=>McDEH]))', re.S)
UNFINISHED = re.compile(r'\x1b(?:\[[<=>?]?[0-9;:]*[ !"$\']?|\][^\x07\x1b]*\x1b?|P[^\x1b]*\x1b?|[()])?')
PRIVATE = {1, 7, 12, 25, 1000, 1002, 1003, 1004, 1005, 1006, 1015, 1016, 1049, 2004, 2026, 2027, 2031, 2048}


class Screen:
    """What a terminal shows after the bytes that it got. An escape sequence that is not here is an error."""

    def __init__(self, rows, cols):
        self.rows, self.cols = rows, cols
        self.x = self.y = 0
        self.style, self.pending, self.last = PLAIN, False, ' '
        self.modes = {7: 1, 25: 1}
        self.shape = self.keyboard = self.other_keys = 0
        self.saved = self.main = None
        self.colours, self.reply, self.rest, self.raw = set(), b'', b'', b''
        self.region = (0, rows - 1)
        self.cells = [self.blank() for _ in range(rows)]

    def blank(self):
        return [(' ', Style(None, self.style.bg, frozenset()))] * self.cols

    def resize(self, rows, cols):
        def fit(cells):
            cells = [(line + [(' ', PLAIN)] * cols)[:cols] for line in cells[:rows]]
            return cells + [[(' ', PLAIN)] * cols for _ in range(rows - len(cells))]
        self.rows, self.cols, self.region = rows, cols, (0, rows - 1)
        self.cells, self.pending = fit(self.cells), False
        if self.main:
            self.main = (fit(self.main[0]),) + self.main[1:]
        self.x, self.y = min(self.x, cols - 1), min(self.y, rows - 1)

    def feed(self, data):
        self.raw += data
        data, half = self.rest + data, b''
        # The end may be a part of a character.
        for n in range(1, min(3, len(data)) + 1):
            if data[-n] >= 0xc0:
                if n < (2 if data[-n] < 0xe0 else 3 if data[-n] < 0xf0 else 4):
                    data, half = data[:-n], data[-n:]
                break
        try:
            text = data.decode()
        except UnicodeDecodeError as e:
            raise Broken('it writes bytes that are not UTF-8: %r' % data[max(0, e.start - 9):e.start + 9])
        i, self.rest = 0, half
        while i < len(text):
            if text[i] == '\x1b':
                m = SEQUENCE.match(text, i)
                if m:
                    self.sequence(m)
                    i = m.end()
                    continue
                if UNFINISHED.fullmatch(text, i):
                    self.rest = text[i:].encode() + half
                    break
                raise Broken('an unknown escape sequence %r' % text[i:i + 20])
            self.put(text[i])
            i += 1

    def put(self, c):
        if c == '\r':
            self.x, self.pending = 0, False
        elif c == '\n':
            self.down()
        elif c == '\b':
            self.x, self.pending = max(0, self.x - 1), False
        elif c == '\t':
            self.x = min(self.cols - 1, self.x // 8 * 8 + 8)
        elif c == '\x07':
            pass
        elif unicodedata.category(c) == 'Cc':
            raise Broken('an unknown control character %r' % c)
        else:
            w = width(c)
            if not w:
                x = self.x if self.pending else self.x - 1
                x -= x > 0 and self.cells[self.y][x][0] == ''
                if x >= 0:
                    text, style = self.cells[self.y][x]
                    self.cells[self.y][x] = (text + c, style)
                return
            if w > self.cols:
                return
            if self.pending or self.x + w > self.cols:
                if self.modes[7]:
                    self.x = 0
                    self.down()
                else:
                    self.x = self.cols - w
            for x in range(self.x, self.x + w):
                self.split(x)
            self.cells[self.y][self.x] = (c, self.style)
            if w == 2:
                self.cells[self.y][self.x + 1] = ('', self.style)
            self.last, self.x = c, self.x + w
            self.pending = self.x == self.cols
            self.x -= self.pending

    def split(self, x):
        """Half of a wide character cannot stay when the other half goes."""
        line = self.cells[self.y]
        if line[x][0] == '' and x:
            line[x - 1] = (' ', line[x - 1][1])
        if x + 1 < self.cols and line[x + 1][0] == '':
            line[x + 1] = (' ', line[x + 1][1])

    def down(self):
        self.pending = False
        if self.y == self.region[1]:
            self.scroll(self.region[0], 1)
        else:
            self.y = min(self.rows - 1, self.y + 1)

    def scroll(self, top, n):
        """The lines from top to the end of the region go up by n, or down if n is negative."""
        bottom = self.region[1] + 1
        part, n = self.cells[top:bottom], max(top - bottom, min(bottom - top, n))
        new = [self.blank() for _ in range(abs(n))]
        self.cells[top:bottom] = part[n:] + new if n >= 0 else new + part[:n]

    def erase(self, y, a, b):
        line = self.cells[y]
        if line[a][0] == '' and a:
            line[a - 1] = (' ', line[a - 1][1])
        if b < self.cols and line[b][0] == '':
            line[b] = (' ', line[b][1])
        line[a:b] = self.blank()[a:b]

    def switch(self, on):
        if on and not self.main:
            self.main = (self.cells, self.x, self.y, self.style)
            self.cells = [self.blank() for _ in range(self.rows)]
        elif not on and self.main:
            self.cells, self.x, self.y, self.style = self.main
            self.main = None
        self.pending = False

    def sequence(self, m):
        kind, args, middle, final, osc, dcs, short = m.groups()
        if osc is not None:
            number = osc.split(';')[0]
            if number in ('4', '10', '11', '12') and '?' not in osc:
                self.colours.add(osc)
                self.modes['colour ' + number] = 1
            elif number in ('104', '110', '111', '112'):
                self.modes['colour %d' % (int(number) - 100)] = 0
            elif number not in ('0', '1', '2', '4', '7', '8', '10', '11', '12', '22', '52'):
                raise Broken('an unknown escape sequence %r' % m.group())
            return
        if dcs is not None:
            if dcs[:2] not in ('+q', '$q'):
                raise Broken('an unknown escape sequence %r' % m.group())
            return
        if short:
            if short == '7':
                self.saved = (self.x, self.y, self.style)
            elif short == '8':
                self.x, self.y, self.style = self.saved or (0, 0, PLAIN)
                self.pending = False
            elif short == 'M':
                self.pending = False
                if self.y == self.region[0]:
                    self.scroll(self.y, -1)
                else:
                    self.y = max(0, self.y - 1)
            elif short in 'DE':
                self.x = 0 if short == 'E' else self.x
                self.down()
            elif short not in ('=', '>', 'H', '(B', ')B'):
                raise Broken('an unknown escape sequence %r' % m.group())
            return
        if final == 'm' and not kind and not middle:
            return self.colour(args)
        a = [int(n or 0) for n in args.replace(':', ';').split(';')]
        n = max(1, a[0])
        what = kind + middle + final
        if what in ('H', 'f'):
            self.y, self.x = min(n, self.rows) - 1, min(max(1, a[1] if len(a) > 1 else 1), self.cols) - 1
        elif what in ('A', 'F'):
            self.y = max(self.region[0] if self.y >= self.region[0] else 0, self.y - n)
            self.x = 0 if what == 'F' else self.x
        elif what in ('B', 'E'):
            self.y = min(self.region[1] if self.y <= self.region[1] else self.rows - 1, self.y + n)
            self.x = 0 if what == 'E' else self.x
        elif what == 'C':
            self.x = min(self.cols - 1, self.x + n)
        elif what == 'D':
            self.x = max(0, self.x - n)
        elif what == 'G':
            self.x = min(n, self.cols) - 1
        elif what == 'd':
            self.y = min(n, self.rows) - 1
        elif what == 'J':
            for y in range(self.rows):
                if a[0] >= 2 or (y < self.y if a[0] == 1 else y > self.y):
                    self.erase(y, 0, self.cols)
            if a[0] < 2:
                self.erase(self.y, *((0, self.x + 1) if a[0] else (self.x, self.cols)))
        elif what == 'K':
            self.erase(self.y, *((self.x, self.cols), (0, self.x + 1), (0, self.cols))[a[0]])
        elif what == 'X':
            self.erase(self.y, self.x, min(self.cols, self.x + n))
        elif what in ('P', '@'):
            self.split(self.x)
            line, n = self.cells[self.y], min(n, self.cols - self.x)
            new = self.blank()[:n]
            line[self.x:] = line[self.x + n:] + new if what == 'P' else new + line[self.x:self.cols - n]
        elif what in ('L', 'M'):
            if self.region[0] <= self.y <= self.region[1]:
                self.scroll(self.y, n if what == 'M' else -n)
        elif what in ('S', 'T'):
            self.scroll(self.region[0], n if what == 'S' else -n)
        elif what == 'b':
            for _ in range(n):
                self.put(self.last)
            return
        elif what == 'r':
            self.region = (n - 1, min(self.rows, a[1] if len(a) > 1 and a[1] else self.rows) - 1)
            self.x = self.y = 0
        elif what == 's':
            self.saved = (self.x, self.y, self.style)
            return
        elif what == 'u':
            self.x, self.y, self.style = self.saved or (0, 0, PLAIN)
        elif what in ('?h', '?l'):
            for mode in a:
                if mode not in PRIVATE:
                    raise Broken('an unknown escape sequence %r' % m.group())
                if mode == 1049:
                    self.switch(final == 'h')
                self.modes[mode] = int(final == 'h')
            return
        elif what == ' q':
            self.shape = a[0]
            return
        elif what in ('>u', '<u', '=u'):  # this terminal has no such keyboard, as many have not, but what is put on must come off
            self.keyboard = self.keyboard + 1 if kind == '>' else max(0, self.keyboard - n) if kind == '<' else a[0]
            return
        elif what == '>m':
            self.other_keys = a[1] if len(a) > 1 else 0
            return
        elif what == 'n' and a[0] == 6:
            self.reply += b'\x1b[%d;%dR' % (self.y + 1, self.x + 1)
            return
        elif what == 'n' and a[0] == 5:
            self.reply += b'\x1b[0n'
            return
        elif what == 'c':
            self.reply += b'\x1b[?62;22c'
            return
        elif what == '?$p':
            self.reply += b'\x1b[?%d;0$y' % a[0]
            return
        elif what in ('?u', '>q', '?n', '>c', 't'):  # questions that a terminal may leave without an answer, and the window's title
            return
        else:
            raise Broken('an unknown escape sequence %r' % m.group())
        self.pending = False

    def colour(self, args):
        fg, bg, attrs = self.style
        # 38:2::R:G:B has an empty place that 38;2;R;G;B has not. 4:3 is a kind of underline.
        args = re.sub(r'([345]8:2):\d*:(\d+:\d+:\d+)', r'\1:\2', args)
        args = re.sub(r'(^|;)4:(\d)', lambda m: m[1] + ('4' if m[2] != '0' else '24'), args)
        a = [int(n or 0) for n in args.replace(':', ';').split(';')]
        while a:
            n, value = a.pop(0), 'no'
            if n == 0:
                fg, bg, attrs = PLAIN
            elif n in (1, 2, 3, 4, 5, 7, 8, 9, 21):
                attrs |= {n}
            elif 22 <= n <= 29:
                attrs -= {22: {1, 2}, 24: {4, 21}}.get(n, {n - 20})
            elif n in (38, 48, 58) and len(a) >= 4 and a[0] == 2:
                value, a = tuple(a[1:4]), a[4:]
            elif n in (38, 48, 58) and len(a) >= 2 and a[0] == 5:
                value, a = a[1], a[2:]
            elif n in (39, 49, 59):
                value = None
            elif 30 <= n <= 37 or 40 <= n <= 47:
                value = n % 10
            elif 90 <= n <= 97 or 100 <= n <= 107:
                value = n % 10 + 8
            else:
                raise Broken('an unknown colour %r' % args)
            if value != 'no':
                self.colours |= {value} - {None}
                if 30 <= n <= 39 or 90 <= n <= 97:
                    fg = value
                elif n < 58 or n >= 100:
                    bg = value
        self.style = Style(fg, bg, attrs)

    def row(self, y):
        return ''.join(c for c, _ in self.cells[y])

    def look(self, y, x):
        """The colours of a cell as the eye sees them: letters, ground."""
        fg, bg, attrs = self.cells[y][x][1]
        return (bg, fg) if 7 in attrs else (fg, bg)

    def standing(self):
        """All that a program must leave as it was, with the cells of the main screen."""
        return dict(cells=[list(line) for line in self.cells], cursor=(self.x, self.y), style=self.style, shape=self.shape, keys=(self.keyboard, self.other_keys),
                    region=self.region, modes={k: v for k, v in self.modes.items() if v != (k in (7, 25))})


# --- The program on its pty

NAMES = dict(Esc='\x1b', CR='\r', NL='\n', BS='\x7f', Del='\x1b[3~', Tab='\t', Space=' ', lt='<', Up='\x1b[A', Down='\x1b[B', Right='\x1b[C', Left='\x1b[D', Home='\x1b[H', End='\x1b[F')


def typed(k):
    if len(k) == 1:
        return k
    return NAMES[k[1:-1]] if k[1:-1] in NAMES else chr(ord(k[3].upper()) & 31)


class Terminal:
    """A program on a pty of its own. Everything that waits here has a limit."""

    def __init__(self, cmd, cwd, rows=24, cols=80, env={}):
        self.master, self.slave = pty.openpty()
        self.screen = Screen(max(1, rows), max(1, cols))
        # Something of the owner's stands on the main screen, and must stand there after.
        self.screen.feed(b'before\r\n$ modal\r\n')
        self.screen.raw = b''
        self.start, self.start_tty = self.screen.standing(), self.tty()
        self.size(rows, cols)
        self.job = subprocess.Popen(cmd, stdin=self.slave, stdout=self.slave, stderr=self.slave, cwd=cwd, env=environment(**env), start_new_session=True,
                                    preexec_fn=lambda: fcntl.ioctl(0, termios.TIOCSCTTY, 0))

    def tty(self):
        # The pty's own side is read, since the other one is dead once the program has ended.
        got = termios.tcgetattr(self.master)
        got[3] &= ~0x20000000  # PENDIN, which macOS sets by itself on the way back from raw mode
        return got

    def size(self, rows, cols):
        fcntl.ioctl(self.master, termios.TIOCSWINSZ, struct.pack('4H', rows, cols, 0, 0))

    def resize(self, rows, cols):
        self.screen.resize(max(1, rows), max(1, cols))
        self.start.update(cells=[list(line) for line in self.screen.main[0]], region=self.screen.region)
        self.size(rows, cols)

    def pump(self, wait):
        """Reads once. True if something came."""
        if not select.select([self.master], [], [], wait)[0]:
            return False
        try:
            data = os.read(self.master, 1 << 16)
        except OSError:
            data = b''
        self.screen.feed(data)
        if self.screen.reply:
            os.write(self.master, self.screen.reply)
            self.screen.reply = b''
        return bool(data)

    def alive(self):
        if self.job.poll() is not None:
            while self.pump(0):
                pass
            raise Broken('it ended with %s: %r' % (self.job.returncode, self.screen.raw[-200:]))

    def send(self, data):
        """One write, and then a wait until the program has read it, so that the next key comes on its own."""
        os.write(self.master, data)
        end, left = time.time() + LIMIT, array.array('i', [1])
        while True:
            self.pump(0.002)
            try:
                fcntl.ioctl(self.slave, termios.FIONREAD, left)
            except OSError:  # the program has left
                return
            if not left[0]:
                break
            self.alive()
            if time.time() > end:
                raise Broken('it does not read its keys')
        if data == b'\x1b':  # nobody types the next key at once, and a program may wait to see if more of an escape sequence comes
            end = time.time() + 0.06
            while time.time() < end:
                self.pump(0.01)

    def keys(self, keys):
        # Before it is in raw mode the terminal would echo a key, and hold it back until the end of the line.
        self.until(lambda: 'it never goes into raw mode' if self.tty()[3] & termios.ICANON else '')
        for k in split_keys(keys):
            k = typed(k)
            self.send((k.replace('[', 'O', 1) if self.screen.modes.get(1) and re.fullmatch(r'\x1b\[[A-DHF]', k) else k).encode())

    def settle(self):
        end = time.time() + LIMIT + 4
        while self.pump(QUIET):
            if time.time() > end:
                raise Broken('it never stops drawing')

    def until(self, wrong):
        """Waits until wrong() has nothing to say."""
        end = time.time() + LIMIT
        while True:
            said = wrong()
            if not said:
                return
            self.alive()
            if time.time() > end:
                raise Broken(said)
            self.pump(0.02)

    def see(self, wrong):
        self.settle()
        self.until(wrong)

    def ended(self):
        end = time.time() + LIMIT
        while self.job.poll() is None:
            self.pump(0.02)
            if time.time() > end:
                raise Broken('it does not leave. Its last lines: %r' % [self.screen.row(y).strip() for y in range(self.screen.rows)[-2:]])
        while self.pump(0.02):
            pass
        return self.job.returncode

    def stop(self):
        if self.job.poll() is None:
            self.job.kill()
        os.close(self.slave)
        os.close(self.master)
        self.job.wait(LIMIT)

    # What the contract says about the screen. Each gives words when it is wrong.

    def status(self):
        return self.screen.row(self.screen.rows - 2)

    def last(self):
        return self.screen.row(self.screen.rows - 1).strip()

    def place(self):
        """The cursor in the status line: line and column, both from 1."""
        found = re.findall(r'(?<![\d:])(\d+):(\d+)(?![\d:])', self.status())
        return tuple(map(int, found[0])) if len(found) == 1 else None

    def mode(self, want):
        got = re.findall(r'(?<![\w-])(%s)(?![\w-])' % '|'.join(MODES), self.status())
        return '' if got == [want] else 'the status line should say %s: %r' % (want, self.status())

    def says(self, words, there=True):
        return '' if (words in self.status()) == there else 'the status line %s %r: %r' % ('lacks' if there else 'still has', words, self.status())

    def message(self):
        return '' if self.last() else 'no message in the last row'

    def picture(self, text):
        """The rows of the text, the cursor on the screen and the cursor in the status line must all agree with the text."""
        s, lines = self.screen, text.split('\n')
        at = self.place()
        if not at:
            return 'no single line:column in the status line %r' % self.status()
        top, left = at[0] - 1 - s.y, at[1] - 1 - s.x
        if not s.modes[25] or s.y >= s.rows - 2 or top < 0 or left < 0:
            return 'the cursor is at row %d column %d, visible %d, and the status line says %d:%d' % (s.y + 1, s.x + 1, s.modes[25], *at)
        for y in range(s.rows - 2):
            line = cells(lines[top + y]) if top + y < len(lines) else []
            if top + y >= len(lines) and s.row(y).strip() == '~':
                continue
            for x in range(s.cols):
                want = line[left + x] if left + x < len(line) else ' '
                got = s.cells[y][x][0]
                # Half of a wide character at an edge is a blank.
                half = want == '' and x == 0 or x == s.cols - 1 and line[left + x + 1:left + x + 2] == ['']
                if got != want and not (half and got == ' '):
                    return 'row %d column %d should show %r of line %d: %r' % (y + 1, x + 1, want, top + y + 1, s.row(y))
        return ''

    def at(self, line, column, text):
        return self.picture(text) or ('' if self.place() == (line, column) else 'the cursor should be at %d:%d: %r' % (line, column, self.status()))

    def ground(self, y, x):
        return self.screen.look(y, x)[1], 7 in self.screen.cells[y][x][1].attrs

    def selected(self, want):
        """want: the cells of the selection as (row, column) from 0. The cell under the cursor may look either way."""
        s = self.screen
        inside = {self.ground(y, x) for y, x in want if (y, x) != (s.y, s.x)}
        # Blank cells after the end of a line are left out, since the contract does not say how far a selection goes there.
        outside = {self.ground(y, x) for y in range(s.rows - 2) for x in range(len(''.join(c or ' ' for c, _ in s.cells[y]).rstrip())) if (y, x) not in want and (y, x) != (s.y, s.x)}
        return '' if len(inside) == 1 and not inside & outside else 'the selection should stand on its own ground, inside %s outside %s' % (inside, outside)

    def restored(self):
        now = self.screen.standing()
        wrong = [k for k in now if now[k] != self.start[k]]
        if self.tty() != self.start_tty:
            wrong.append('the settings of the tty')
        if wrong or self.screen.main:
            raise Broken('the terminal is not as before: %s %s' % (', '.join(wrong), {k: now[k] for k in wrong if k in now and k != 'cells'}))


def cells(line):
    """A line of text as the cells that the contract gives it."""
    out = []
    for c in line:
        if c == '\t':
            out += [' '] * (8 - len(out) % 8)
        elif c < ' ' or c == '\x7f':
            out += ['^', chr(ord(c) ^ 64)]
        elif not width(c):
            out[-1 - (out[-1] == '')] += c
        else:
            out += [c] + [''] * (width(c) - 1)
    return out


def environment(**more):
    home = ROOT + '/tmp/home'
    return dict(PATH='/usr/bin:/bin', LC_ALL='en_US.UTF-8', TERM='xterm-256color', COLORTERM='truecolor', HOME=home,
                **{'XDG_%s_HOME' % n: home + '/' + n for n in ('CONFIG', 'DATA', 'STATE', 'CACHE')}, **more)


# --- The checks

CHECKS = []
SOURCES = {'saving': 'live Neovim', 'files': 'the contract', 'leaving': 'the contract', 'screen': 'the contract', 'look': 'the contract and research/look.md'}


class Desk:
    """A folder and the programs of one check."""

    def __init__(self, program, dir):
        self.program, self.dir, self.started = program, dir, []

    def path(self, name):
        return self.dir + '/' + name

    def write(self, name, data):
        with open(self.path(name), 'wb') as f:
            f.write(data if isinstance(data, bytes) else data.encode())

    def read(self, name):
        with open(self.path(name), 'rb') as f:
            return f.read()

    def start(self, *args, **more):
        self.started.append(Terminal([self.program, *args], self.dir, **more))
        return self.started[-1]

    def edit(self, text, keys='', name='some.txt', **more):
        """The program with a file that holds text, after it has drawn itself. No text leaves the file as it is, or missing."""
        if text is not None:
            self.write(name, text)
        t = self.start(name, **more)
        t.until(lambda: '' if t.screen.main and (t.screen.rows < 3 or t.status().strip()) else 'it draws no status line')
        t.keys(keys)
        t.settle()
        return t

    def plain(self, *args):
        """The program with its output in a pipe: exit code and output."""
        got = subprocess.run([self.program, *args], cwd=self.dir, env=environment(), stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=LIMIT)
        return got.returncode, got.stdout

    def stop(self):
        for t in self.started:
            t.stop()


def check(group, name):
    def add(f):
        CHECKS.append((group, name, f))
        return f
    return add


def same(want, got, what='the file'):
    if want == got:
        return
    if isinstance(want, bytes):
        n = next((i for i, (a, b) in enumerate(zip(want, got)) if a != b), min(len(want), len(got)))
        want, got, what = want[max(0, n - 20):n + 40], got[max(0, n - 20):n + 40], '%s, near byte %d,' % (what, n)
    raise Broken('%s should be %r and is %r' % (what, want, got))


def need(truth, words):
    if not truth:
        raise Broken(words)


# Saving: the same keys go to Neovim and to the program, and the bytes on disk are compared.

CODE = '''def total(items):
\tsum = 0
\tfor item in items:
\t\tsum += item.price
\treturn sum


def main():
\titems = load("items.json")
\tprint(total(items))
'''
SAVES = [
    ('a word is renamed with cw and the dot', CODE, '/sum<CR>cwresult<Esc>n.n.:w<CR>'),
    ('a function is moved to the end', CODE, 'd5jddGo<Esc>pGo<BS># the end<Esc>:w<CR>'),
    ('a list is made with a macro and a substitute', 'milk\neggs\nbread and butter\n', 'qaI- <Esc>A,<Esc>jq2@a:%s/and/with/<CR>:w<CR>'),
    ('a column goes with a block, and another comes in', 'one two\nthree four\nfive six\n', '<C-v>jjdu<C-v>jjI> <Esc>:w<CR>'),
    ('two saves with work between them', CODE, 'ggOfirst<Esc>:w<CR>Gosecond<Esc>ggdd:w<CR>'),
    ('no final newline', 'one\ntwo', 'x:w<CR>'),
    ('no final newline, :x with no change', 'one\ntwo', ':x<CR>'),
    ('no final newline, :wq with no change', 'one\ntwo', ':wq<CR>'),
    ('an empty file stays empty', '', ':w<CR>'),
    ('an empty file gets text', '', 'ihello<CR>world<Esc>:w<CR>'),
    ('the only line goes with dd', 'only\n', 'dd:w<CR>'),
    ('the only line is emptied with D', 'only\n', 'D:w<CR>'),
    ('one empty line', '\n', ':w<CR>'),
    ('a new file', None, 'ihello<Esc>:wq<CR>'),
    ('a new file with nothing in it', None, ':w<CR>'),
    ('CRLF', 'one\r\ntwo\r\nthree\r\n', 'jonew line<Esc>ggJ:w<CR>'),
    ('CRLF and no final newline', 'one\r\ntwo', 'x:w<CR>'),
    ('CRLF on the only line, with the text gone', 'one\r\n', 'D:w<CR>'),
    ('mixed line ends, the CR last', 'one\ntwo\r\nthree\r\n', 'jA!<Esc>o<Esc>:w<CR>'),
    ('mixed line ends, the CR first', 'one\r\ntwo\nthree\r\n', 'xjx:w<CR>'),
    ('tabs', '\tone\n\t\ttwo\n        three\n', 'A\tend<Esc>jx>>jI<Tab><Esc>:w<CR>'),
    ('wide and combining characters', '界面 wide\ncafe\N{COMBINING ACUTE ACCENT} au lait\n😀 face\n', 'xj03lxjA 漢字<Esc>ggP:w<CR>'),
    ('control characters and a NUL', 'a\0b\x01c\x1b[31m\x7f\nsecond\n', 'jx:w<CR>'),
    ('a byte order mark', '\N{ZERO WIDTH NO-BREAK SPACE}one\ntwo\n', 'x:w<CR>'),
    ('a line of 20,000 characters', 'word ' * 4000 + '\nshort\n', '$xj~:w<CR>'),
]


def neovim(text, keys):
    n = run.Neovim()
    try:
        n.open(text)
        if keys.endswith((':wq<CR>', ':x<CR>')):
            n.type(split_keys(keys)[:-1])
            n.send(pack([0, 0, 'nvim_input', ['<CR>']]))
            n.job.wait(run.WAIT)
        else:
            n.type(split_keys(keys))
        with open(n.dir.name + '/text', 'rb') as f:
            return f.read()
    finally:
        n.stop()


def save(text, keys):
    def go(d):
        want = neovim(text, keys)
        t = d.edit(text, keys)
        if not keys.endswith(':w<CR>'):
            same(0, t.ended(), 'the exit code')
        end = time.time() + LIMIT
        while time.time() < end and not (os.path.exists(d.path('some.txt')) and d.read('some.txt') == want):
            t.pump(0.05)
        same(want, d.read('some.txt'))
    return go


for name, text, keys in SAVES:
    check('saving', name)(save(text, keys))


@check('files', 'permissions stay')
def _(d):
    for mode in (0o755, 0o640, 0o600):
        d.write('some.txt', 'one\n')
        os.chmod(d.path('some.txt'), mode)
        d.edit(None, 'x:wq<CR>').ended()
        same(b'ne\n', d.read('some.txt'))
        same(oct(mode), oct(os.stat(d.path('some.txt')).st_mode & 0o7777), 'the permissions')


@check('files', 'a link is followed')
def _(d):
    os.mkdir(d.path('there'))
    d.write('there/real.txt', 'one\n')
    os.chmod(d.path('there/real.txt'), 0o640)
    os.symlink('there/real.txt', d.path('link'))
    d.edit(None, 'x:wq<CR>', name='link').ended()
    same('there/real.txt', os.path.islink(d.path('link')) and os.readlink(d.path('link')), 'the link')
    same(b'ne\n', d.read('there/real.txt'))
    same(oct(0o640), oct(os.stat(d.path('there/real.txt')).st_mode & 0o7777), 'the permissions')


@check('files', 'a save that fails says so, keeps the text and stays')
def _(d):
    os.mkdir(d.path('shut'), 0o555)
    for name in ('shut/new.txt', 'missing/new.txt'):
        t = d.edit(None, 'ihello<Esc>:w<CR>', name=name)
        t.see(lambda: t.message() or t.says('[+]') or t.at(1, 5, 'hello'))
        t.keys(':wq<CR>')
        t.see(lambda: t.message() or t.says('[+]') or t.at(1, 5, 'hello'))
        need(not os.path.exists(d.path(name)), 'a file came from nowhere')
        t.keys(':q!<CR>')
        same(0, t.ended(), 'the exit code')
        t.restored()


@check('files', 'a file that is hard to write is saved, or it says that it is not')
def _(d):
    os.mkdir(d.path('shut'))
    d.write('shut/old.txt', 'one\n')
    os.chmod(d.path('shut'), 0o555)
    d.write('locked.txt', 'one\n')
    os.chmod(d.path('locked.txt'), 0o444)
    for name in ('shut/old.txt', 'locked.txt'):
        t = d.edit(None, 'x:w<CR>', name=name)
        t.see(lambda: t.at(1, 1, 'ne'))
        same(b'one\n' if '[+]' in t.status() else b'ne\n', d.read(name))
        need('[+]' not in t.status() or t.last(), 'it is not saved and nothing is said')
    same(oct(0o444), oct(os.stat(d.path('locked.txt')).st_mode & 0o7777), 'the permissions')
    same(['locked.txt', 'shut'], sorted(os.listdir(d.dir)), 'the folder')


def refused(d, name):
    t = d.start(name)
    same(1, t.ended(), 'the exit code')
    need(t.screen.raw.strip(), 'it says nothing')
    need(b'\x1b' not in t.screen.raw, 'the screen changed: %r' % t.screen.raw[:80])
    need(t.tty() == t.start_tty, 'the settings of the tty changed')


@check('files', 'text that is not UTF-8 is refused and not touched')
def _(d):
    for bad in (b'one\ntwo \xff\n', b'caf\xe9\n', b'cut \xe7\x95', b'half a pair \xed\xa0\x80\n', b'too long \xc0\xaf\n'):
        d.write('some.txt', bad)
        before = os.stat(d.path('some.txt')).st_mtime_ns
        refused(d, 'some.txt')
        same(bad, d.read('some.txt'))
        same(before, os.stat(d.path('some.txt')).st_mtime_ns, 'the time of the file')


@check('files', 'a folder and an unreadable file are refused')
def _(d):
    os.mkdir(d.path('folder'))
    refused(d, 'folder')
    d.write('secret.txt', 'one\n')
    os.chmod(d.path('secret.txt'), 0)
    refused(d, 'secret.txt')


@check('files', 'the CR of a CRLF file is not shown, and that of a mixed file is')
def _(d):
    t = d.edit('one\r\ntwo\r\n', '$')
    t.see(lambda: t.at(1, 3, 'one\ntwo'))
    t = d.edit('one\ntwo\r\n', 'j')
    t.see(lambda: t.at(2, 1, 'one\ntwo\r'))


@check('files', 'saving leaves no other file behind')
def _(d):
    d.edit('one\n', 'x:w<CR>x:w<CR>x:wq<CR>').ended()
    same(['some.txt'], os.listdir(d.dir), 'the folder')


# Leaving

@check('leaving', ':q with nothing changed')
def _(d):
    t = d.edit('one\n', 'l:q<CR>')
    same(0, t.ended(), 'the exit code')
    t.restored()
    same(b'one\n', d.read('some.txt'))


@check('leaving', ':q is refused with changes, and :q! drops them')
def _(d):
    t = d.edit('one\n', 'x:q<CR>')
    t.see(lambda: t.message() or t.says('[+]') or t.mode('NORMAL') or t.at(1, 1, 'ne'))
    t.keys('x')
    t.see(lambda: t.at(1, 1, 'e'))
    t.keys(':q!<CR>')
    same(0, t.ended(), 'the exit code')
    t.restored()
    same(b'one\n', d.read('some.txt'))


@check('leaving', ':wq and :x save and leave')
def _(d):
    for line in (':wq<CR>', ':x<CR>'):
        t = d.edit('one\n', 'x' + line)
        same(0, t.ended(), 'the exit code')
        t.restored()
        same(b'ne\n', d.read('some.txt'))


@check('leaving', ':x writes only when something changed, and :wq always')
def _(d):
    for line, writes in ((':x<CR>', False), ('xu:x<CR>', False), (':wq<CR>', True)):
        d.write('some.txt', 'one\n')
        os.utime(d.path('some.txt'), (10 ** 9, 10 ** 9))
        d.edit(None, line).ended()
        same(writes, os.stat(d.path('some.txt')).st_mtime != 10 ** 9, 'a write after ' + line)


@check('leaving', 'a new file is not made without a save')
def _(d):
    same(0, d.edit(None, ':q<CR>').ended(), 'the exit code')
    d.edit(None, 'ihello<Esc>:q!<CR>').ended()
    same([], os.listdir(d.dir), 'the folder')


@check('leaving', 'undo back to what is on disk is clean')
def _(d):
    t = d.edit('one\n')
    for keys, there in (('x', True), ('u', False), ('<C-r>', True), (':w<CR>', False), ('u', True), ('<C-r>', False), ('u', True), (':w<CR>', False)):
        t.keys(keys)
        t.see(lambda: t.says('[+]', there))
    t.keys(':q<CR>')
    same(0, t.ended(), 'the exit code')
    same(b'one\n', d.read('some.txt'))


@check('leaving', 'a missing final newline is no change, before and after a save')
def _(d):
    t = d.edit('one')
    t.see(lambda: t.says('[+]', False))
    t.keys(':w<CR>')
    t.see(lambda: t.says('[+]', False))
    t.keys(':q<CR>')
    same(0, t.ended(), 'the exit code')
    same(b'one\n', d.read('some.txt'))


@check('leaving', 'a line that is not in the table is an error')
def _(d):
    t = d.edit('one\n', 'x')
    for line in (':w other.txt', ':qa!', ':wq other.txt', ':frobnicate', ':e other.txt'):
        t.keys(line + '<CR>')
        t.see(lambda: t.message() or t.says('[+]') or t.mode('NORMAL') or t.at(1, 1, 'ne'))
    same(['some.txt'], os.listdir(d.dir), 'the folder')
    same(b'one\n', d.read('some.txt'))


@check('leaving', 'a signal ends it and the terminal is as before')
def _(d):
    for sent, keys in ((signal.SIGTERM, 'x'), (signal.SIGTERM, 'xihalf'), (signal.SIGHUP, 'v')):
        t = d.edit('one\n', keys)
        t.job.send_signal(sent)
        t.ended()
        t.restored()
        same(b'one\n', d.read('some.txt'))


# The screen

@check('screen', 'the first screen')
def _(d):
    t = d.edit(CODE, name='code.py')
    # The first line has no tab, so the cursor is at 1:1 whatever a cursor on a tab does.
    t.see(lambda: t.at(1, 1, CODE[:-1]) or t.mode('NORMAL') or t.says('code.py') or t.says('[+]', False) or t.says('recording', False))
    need(t.screen.shape in (1, 2), 'the cursor should be a block, and its shape is %d' % t.screen.shape)


@check('screen', 'an empty file and a new one')
def _(d):
    for name, text in (('empty.txt', ''), ('new.txt', None)):
        t = d.edit(text, name=name)
        t.see(lambda: t.at(1, 1, '') or t.mode('NORMAL') or t.says(name) or t.says('[+]', False))


@check('screen', 'every mode has its word')
def _(d):
    t = d.edit('one two\nthree\n')
    for keys, word in (('i', 'INSERT'), ('R', 'REPLACE'), ('v', 'VISUAL'), ('V', 'V-LINE'), ('<C-v>', 'V-BLOCK'), (':', 'COMMAND'), ('/', 'COMMAND'), ('?', 'COMMAND')):
        t.keys(keys)
        t.see(lambda: t.mode(word))
        t.keys('<Esc>')
        t.see(lambda: t.mode('NORMAL'))


@check('screen', 'the cursor has the shape of its mode')
def _(d):
    t = d.edit('one two\n')
    for keys, shapes in (('i', (5, 6)), ('<Esc>', (1, 2)), ('R', (3, 4)), ('<Esc>', (1, 2)), ('v', (1, 2)), ('<Esc>', (1, 2)), ('cw', (5, 6))):
        t.keys(keys)
        t.see(lambda: '' if t.screen.shape in shapes else 'the shape after %s is %d and not one of %s' % (keys, t.screen.shape, shapes))


@check('screen', 'tabs stop at 8')
def _(d):
    text = '\tone\nab\ttwo\n1234567\tx\n12345678\ty'
    t = d.edit(text + '\n', 'fo')
    t.see(lambda: t.at(1, 9, text))
    for keys, line, column in (('j', 2, 9), ('0lll', 2, 9), ('j$', 3, 9), ('j$', 4, 17)):
        t.keys(keys)
        t.see(lambda: t.at(line, column, text))
    t.keys('0i<Tab>')
    t.see(lambda: t.at(4, 9, text.replace('12345678', '\t12345678')))


@check('screen', 'wide and combining characters')
def _(d):
    text = 'a界面b\ncafe\N{COMBINING ACUTE ACCENT} x\n😀 y'
    t = d.edit(text + '\n', 'l')
    t.see(lambda: t.at(1, 2, text))
    for keys, line, column in (('l', 1, 4), ('l', 1, 6), ('j0fx', 2, 6), ('hh', 2, 4), ('j$', 3, 4), ('A漢', 3, 7)):
        t.keys(keys)
        t.see(lambda: t.at(line, column, text + keys[1:] if keys[0] == 'A' else text))


@check('screen', 'a control character shows as ^X and never reaches the terminal')
def _(d):
    text = 'a\x01b\x7fc\x1b[31mred\x1b]0;title\x07'
    t = d.edit(text + '\n', 'fr')
    t.see(lambda: t.at(1, 14, text))
    t.keys('0fb')
    t.see(lambda: t.at(1, 4, text))
    need(b'\x1b]0;title' not in t.screen.raw, 'an escape sequence of the file went out')


@check('screen', 'a long line moves sideways with the cursor')
def _(d):
    long = ' '.join('w%03d' % n for n in range(60))
    text = 'short\n' + long + '\nend'
    t = d.edit(text + '\n', 'j')
    t.see(lambda: t.at(2, 1, text))
    for keys, column in (('$', 299), ('b', 296), ('30b', 146), ('0', 1), ('17w', 86), ('$', 299)):
        t.keys(keys)
        t.see(lambda: t.at(2, column, text))
    t.keys('AXY')
    text = text.replace(long, long + 'XY')
    t.see(lambda: t.at(2, 302, text))
    t.keys('<Esc>j')
    t.see(lambda: t.at(3, 3, text))


@check('screen', 'a long line of wide characters and tabs')
def _(d):
    text = 'x' + '界' * 70 + '\t' + '面' * 20
    t = d.edit(text + '\n', '$')
    t.see(lambda: t.at(1, 183, text))
    for _ in range(4):
        t.keys('20h')
        t.see(lambda: t.picture(text))
    t.keys('0')
    t.see(lambda: t.at(1, 1, text))


LONG = '\n'.join('line %d' % n for n in range(1, 101))


@check('screen', 'the view goes up and down with the cursor')
def _(d):
    t = d.edit(LONG + '\n')
    for keys, line in (('21j', 22), ('j', 23), ('j', 24), ('G', 100), ('20k', 80), ('5k', 75), ('50G', 50), ('gg', 1), ('/line 9<CR>', 9), ('n', 90)):
        t.keys(keys)
        t.see(lambda: t.at(line, 1, LONG))


@check('screen', 'the view follows a text that grows and shrinks')
def _(d):
    t = d.edit(LONG + '\n', 'Go<Esc>')
    t.see(lambda: t.at(101, 1, LONG + '\n'))
    t.keys('u')
    t.see(lambda: t.picture(LONG))
    t.keys('50Gd49k')
    t.see(lambda: t.at(1, 1, LONG[LONG.index('line 51'):]))
    t.keys('dG')
    t.see(lambda: t.at(1, 1, ''))


@check('screen', 'the line being typed is in the last row, with the cursor')
def _(d):
    t = d.edit('one two\nthree\n')

    def typing(want):
        s = t.screen
        got = s.row(s.rows - 1).rstrip()
        return '' if got == want and (s.y, s.x) == (s.rows - 1, len(want)) and s.modes[25] else 'the last row should be %r with the cursor after it: %r, cursor at row %d column %d' % (want, got, s.y + 1, s.x + 1)
    for first in ':/?':
        t.keys(first + 'th')
        t.see(lambda: typing(first + 'th'))
        t.keys('<BS> x')
        t.see(lambda: typing(first + 't x') or t.mode('COMMAND'))
        t.keys('<Esc>')
        t.see(lambda: t.at(1, 1, 'one two\nthree') or ('' if 't x' not in t.last() else 'the typed line is still there'))


@check('screen', 'a typed line longer than the window keeps its end and the cursor')
def _(d):
    t = d.edit('one\n', ':' + 'abcdefghij' * 5 + 'END', cols=30)
    t.see(lambda: '' if t.screen.y == t.screen.rows - 1 and 'ghijEND' in t.last() else 'the end of the line is not there: %r' % t.last())
    t.keys('<Esc>')
    t.see(lambda: t.at(1, 1, 'one'))


@check('screen', 'an error of the engine is in the last row, and the text as it was')
def _(d):
    for keys in ('/nowhere<CR>', ':s/nowhere/x/<CR>', '/\\(<CR>'):
        t = d.edit('one\n')
        before = t.last()
        t.keys(keys)
        t.see(lambda: t.message() or ('' if t.last() not in (before, keys[:-4]) else 'no message') or t.at(1, 1, 'one') or t.mode('NORMAL'))


@check('screen', 'a macro that records is named')
def _(d):
    t = d.edit('one two\n', 'qa')
    t.see(lambda: t.says('recording @a'))
    t.keys('xiy<Esc>')
    t.see(lambda: t.says('recording @a'))
    t.keys('q')
    t.see(lambda: t.says('recording', False) or t.at(1, 1, 'yne two'))


@check('screen', 'the unfinished command is in the status line')
def _(d):
    t = d.edit('one two\nthree\n', name='x')
    for keys in ('2d', '"a3', 'g', 'f', '12'):
        t.keys(keys)
        t.see(lambda: t.says(keys))
        t.keys('<Esc>')
        # One letter can stand there for another reason.
        t.see(lambda: t.at(1, 1, 'one two\nthree') or (len(keys) > 1 and t.says(keys, False)))


def block(rows, a, b):
    return {(y, x) for y in rows for x in range(a, b)}


@check('screen', 'a selection by character')
def _(d):
    text = 'one two three\nfour five\nsix'
    t = d.edit(text + '\n', 'wve')
    t.see(lambda: t.selected(block([0], 4, 7)) or t.at(1, 7, text))
    ground = t.ground(0, 4)
    t.keys('j')
    t.see(lambda: t.selected(block([0], 4, 13) | block([1], 0, 7)))
    t.keys('<Esc>')
    t.see(lambda: '' if ground not in [t.ground(0, x) for x in range(13)] else 'the selection is still drawn')
    t.keys('vk0')
    t.see(lambda: t.selected(block([0], 0, 13) | block([1], 0, 7)))


@check('screen', 'a selection by line and by block')
def _(d):
    text = 'one two three\nfour five six\nseven\neight nine'
    t = d.edit(text + '\n', 'jwVj')
    t.see(lambda: t.selected(block([1], 0, 13) | block([2], 0, 5)))
    t.keys('<Esc>gg0l<C-v>jjll')
    t.see(lambda: t.selected(block([0, 1, 2], 1, 4)))


@check('screen', 'a selection over wide characters, and one longer than the window')
def _(d):
    t = d.edit('a界面b\nx\n', 'lvl')
    t.see(lambda: t.selected(block([0], 1, 5)))
    t = d.edit(LONG + '\n', 'VG')
    t.see(lambda: t.at(100, 1, LONG) or t.selected({(y, x) for y in range(22) for x in range(len(t.screen.row(y).rstrip()))}))


@check('screen', 'a new size of the window is drawn at once')
def _(d):
    t = d.edit(LONG + '\n', '20G')
    for rows, cols in ((30, 100), (10, 40), (24, 80), (50, 132), (5, 60)):
        t.resize(rows, cols)
        t.see(lambda: t.at(20, 1, LONG) or t.mode('NORMAL'))
    t.resize(24, 80)
    t.keys('$x')
    t.see(lambda: t.at(20, 6, LONG.replace('line 20', 'line 2')))


@check('screen', 'a new size with a long line and a line being typed')
def _(d):
    text = 'x' * 70 + 'end'
    t = d.edit(text + '\n', '$')
    t.resize(20, 30)
    t.see(lambda: t.at(1, 73, text))
    t.keys(':s/x/y')
    t.resize(12, 50)
    t.see(lambda: '' if t.last() == ':s/x/y' and (t.screen.y, t.screen.x) == (11, 6) else 'the typed line is not in the last row: %r' % t.last())


@check('screen', 'a tiny window never crashes it')
def _(d):
    t = d.edit(LONG + '\n', '20G')
    for rows, cols in ((3, 20), (2, 10), (1, 80), (1, 1), (24, 1), (24, 2), (3, 3), (0, 0)):
        t.resize(rows, cols)
        t.keys('jkix<Esc>uv<Esc>:<Esc>')
        t.settle()
        t.alive()
    t.resize(24, 80)
    t.see(lambda: t.at(20, 1, LONG) or t.mode('NORMAL') or t.says('[+]', False))
    for rows, cols in ((1, 1), (2, 5), (0, 0)):
        t = d.edit('one\n', 'x', rows=rows, cols=cols)
        t.resize(24, 80)
        t.see(lambda: t.at(1, 1, 'ne'))
        t.keys(':q!<CR>')
        same(0, t.ended(), 'the exit code')
        t.restored()


@check('screen', 'keys that come all at once are all taken')
def _(d):
    t = d.edit('', 'i')
    t.send(b'the quick brown fox ' * 3 + b'\r' + b'jumps over ' * 5)
    text = 'the quick brown fox ' * 3 + '\n' + 'jumps over ' * 5
    t.see(lambda: t.at(2, 56, text))


@check('screen', 'nothing is drawn when nothing changes')
def _(d):
    t = d.edit('one\n', 'vl<Esc>')
    before = len(t.screen.raw)
    end = time.time() + 1.5
    while time.time() < end:
        t.pump(0.1)
    same(before, len(t.screen.raw), 'the number of bytes after 1.5 s without a key')


# The look

STATES = ('', 'x', 'i', '<Esc>R', '<Esc>vl', '<Esc>V', '<Esc>:s/a', '<Esc>/nowhere<CR>', 'qa', 'q2d', '<Esc>:q<CR>')


def between(c, a, b):
    """Whether a colour is on the way from a to b."""
    far = max(range(3), key=lambda i: abs(a[i] - b[i]))
    t = (c[far] - a[far]) / (b[far] - a[far])
    return -0.02 <= t <= 1.02 and all(abs(a[i] + t * (b[i] - a[i]) - c[i]) <= 3 for i in range(3))


def palette(t, letters, grounds, pane):
    """Every colour that stands on the screen must be one of the look, exactly."""
    s = t.screen
    for y in range(s.rows):
        for x in range(s.cols):
            c, style = s.cells[y][x]
            fg, bg = s.look(y, x)
            where = 'row %d column %d %r' % (y + 1, x + 1, c)
            if 2 in style.attrs:
                return '%s is made faint, so its colour is not exact' % where
            # Very dark purple has no exact value in the look, so any that is dark and of no other hue will do.
            dark = isinstance(bg, tuple) and max(bg) <= 48 and bg[2] >= bg[0] >= bg[1]
            if bg is not None and bg not in grounds and (pane or not dark):
                return '%s has the ground %s' % (where, bg)
            if c.strip() == '':
                continue
            if pane and bg in grounds and fg not in (NEON, BRIGHT):
                return '%s has the letters %s on a neon ground' % (where, fg)
            line = not pane and unicodedata.name(c[0], '').startswith('BOX DRAWINGS') and isinstance(fg, tuple) and any(between(fg, a, b) for a, b in ((PURPLE, BLUE), (BLUE, PINK), (PINK, PURPLE)))
            # The look names a red and gives no value.
            red = y == s.rows - 1 and isinstance(fg, tuple) and fg[0] >= 180 and max(fg[1:]) <= 110
            if fg is not None and fg not in letters and not line and not red:
                return '%s has the colour %s' % (where, fg)
    return ''


def glows(t, wanted):
    s, y = t.screen, t.screen.rows - 2
    seen = {s.look(y, x)[1] for x in range(s.cols)} | {s.look(y, x)[0] for x in range(s.cols) if s.cells[y][x][0].strip()}
    return '' if seen & wanted else 'none of %s in the status line, only %s' % (wanted, seen)


def ground_is(t, want):
    got = [t.screen.look(0, x)[1] for x in (0, 4, 5)]
    return '' if got[1:] == [want] * 2 and got[0] != want else 'the ground of the selection should be %s, and before it, in it and in it stand %s' % (want, got)


PANE = {'PH_PANE': 'pane-7731'}


@check('look', 'outside a ph pane: purple, blue and hot pink')
def _(d):
    t = d.edit('one a two\nthree\n')
    for keys in STATES:
        t.keys(keys)
        t.see(lambda: palette(t, {PURPLE, BLUE, PINK, BRIGHT, NAME, DIM, AMBER, GREEN}, {SELECTED, PURPLE, BLUE, PINK}, False) or glows(t, {PURPLE, BLUE, PINK}))


@check('look', 'outside a ph pane: the ground of a selection')
def _(d):
    t = d.edit('one two three\nfour\n', 'wve')
    t.see(lambda: ground_is(t, SELECTED))


@check('look', 'in a ph pane: the two neon colours and nothing near them')
def _(d):
    t = d.edit('one a two\nthree\n', env=PANE)
    for keys in STATES:
        t.keys(keys)
        t.see(lambda: palette(t, {NEON, BRIGHT, NAME, DIM, AMBER, GREEN}, {NEON, NEON_GROUND}, True) or glows(t, {NEON, NEON_GROUND}))
    need(PANE['PH_PANE'].encode() not in t.screen.raw, 'the value of PH_PANE is shown')


@check('look', 'in a ph pane: the ground of a selection')
def _(d):
    t = d.edit('one two three\nfour\n', 'wve', env=PANE)
    t.see(lambda: ground_is(t, NEON_GROUND))


@check('look', 'NO_COLOR gives no colour, in and outside a ph pane')
def _(d):
    for env in ({'NO_COLOR': '1'}, {'NO_COLOR': '1', **PANE}):
        t = d.edit('one two three\nfour\n', 'wve', env=env)
        t.see(lambda: t.selected(block([0], 4, 7)))
        t.keys('<Esc>gg0')
        for keys in STATES:
            t.keys(keys)
            t.settle()
            need(not t.screen.colours, 'a colour in spite of NO_COLOR: %s' % list(t.screen.colours)[:3])


@check('look', 'the usage line is plain, in a terminal and in a pipe')
def _(d):
    d.write('some.txt', 'one\n')
    for args, code in ((['--help'], 0), ([], 2), (['some.txt', 'other.txt'], 2)):
        t = d.start(*args)
        same(code, t.ended(), 'the exit code of %s in a terminal' % args)
        got, out = d.plain(*args)
        same(code, got, 'the exit code of %s in a pipe' % args)
        for data in (t.screen.raw, out):
            need(b'\x1b' not in data, 'an escape sequence in the usage line: %r' % data[:80])
            same(1, len(data.strip().splitlines()), 'the number of lines of usage')
            need(b'modal' in data, 'the usage does not name the program: %r' % data)


@check('look', 'a file with the output in a pipe is refused, plain')
def _(d):
    d.write('some.txt', 'one\n')
    code, out = d.plain('some.txt')
    same(2, code, 'the exit code')
    need(out.strip() and b'\x1b' not in out and len(out.strip().splitlines()) == 1, 'not one plain line: %r' % out[:80])


# --- The proof of the emulator

PROOF = [
    ('text', ''), ('scrolled', '30Gzt'), ('back', 'gg'), ('lines gone', '5dd'), ('lines back', 'u'), ('a line typed', 'Ohello 界 wide<Esc>'),
    ('insert', '0iab<Tab>c<Esc>'), ('end', 'G'), ('sideways', ':set nowrap<CR>gg/longest<CR>$'), ('sideways back', '0'), ('selection', 'ggvjj$'), ('block', '<Esc>gg<C-v>5j3l'),
    ('split', '<Esc>:split<CR>'), ('split scrolled', '10j20k<C-d>'), ('upright split', ':vsplit<CR><C-d>'), ('closed', ':only<CR>'), ('typed line', ':echo "x'), ('message', '"<CR>'),
    ('smaller', (15, 50)), ('small and moved', 'Gzb'), ('larger', (40, 120)),
]
GRID = '''
local cells = {}
for y = 1, vim.o.lines do
  local row = {}
  for x = 1, vim.o.columns do row[x] = vim.fn.screenstring(y, x) end
  cells[y] = row
end
return vim.json.encode({ cells = cells, cursor = { vim.fn.screenrow() - 1, vim.fn.screencol() - 1 }, mode = vim.fn.mode() })
'''


class Socket(run.Neovim):
    """run.Neovim's calls, over a socket to a Neovim that draws on our pty."""

    def __init__(self, path):
        self.socket, self.buf, self.ids = socket.socket(socket.AF_UNIX), b'', 0
        self.socket.settimeout(run.WAIT)
        self.socket.connect(path)

    def send(self, data):
        self.socket.sendall(data)

    def more(self):
        data = self.socket.recv(1 << 16)
        if not data:
            raise Broken('it ended')
        self.buf += data


def prove(dir):
    """Neovim draws, the emulator reads, and Neovim says what stands in every cell."""
    text = ''.join('%d 界面 cafe\N{COMBINING ACUTE ACCENT} \t tab 😀 %s\n' % (n, 'word ' * (n % 23)) for n in range(1, 60)) + 'longest ' * 40 + '\n'
    with open(dir + '/text', 'w') as f:
        f.write(text)
    t = Terminal(['/opt/homebrew/bin/nvim', '-u', 'NONE', '-i', 'NONE', '-n', '--listen', './s', '--cmd', 'set shell=/usr/bin/false termguicolors',
                  '--cmd', 'hi Visual guifg=#e6e6e6 guibg=#32224d gui=NONE cterm=NONE', 'text'], dir)
    bad = 0
    try:
        t.until(lambda: '' if os.path.exists(dir + '/s') and t.screen.main else 'Neovim does not start')
        t.settle()
        os.chdir(dir)  # the path of a socket may have 104 bytes, so it must be a relative one
        rpc = Socket('s')
        os.chdir(ROOT)
        for name, keys in PROOF:
            t.resize(*keys) if isinstance(keys, tuple) else t.keys(keys)
            t.settle()
            s = t.screen
            want = json.loads(rpc.call('nvim_exec_lua', GRID, []))
            t.settle()
            wrong = [(y, x, b, a[0]) for y, (line, other) in enumerate(zip(s.cells, want['cells'])) for x, (a, b) in enumerate(zip(line, other)) if a[0] != b]
            if (len(want['cells']), len(want['cells'][0])) != (s.rows, s.cols):
                wrong.append('the sizes differ')
            if want['mode'] == 'c':  # there Neovim counts rows from the top of its message area, which is the last row
                want['cursor'][0] += s.rows - 1
            if want['cursor'] != [s.y, s.x]:
                wrong.append('the cursor is at %s and here at %s' % (want['cursor'], [s.y, s.x]))
            if (want['mode'] in 'vV\x16') != any(s.look(y, x)[1] == SELECTED for y in range(s.rows) for x in range(s.cols)):
                wrong.append('the ground of the selection')
            bad += bool(wrong)
            print('%-16s %d cells, %d wrong %s' % (name, s.rows * s.cols, len(wrong), wrong[:4] or ''), flush=True)
        rpc.socket.close()
        t.keys(':qa!<CR>')
        t.ended()
        t.start['shape'] = 2  # Neovim leaves a block whatever was there, as terminfo tells it to. The contract asks for more.
        t.restored()
        print('left             the terminal is as before, but for the shape of the cursor')
    finally:
        t.stop()
    return bad


def main():
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument('--program', help='path of the terminal program, target/release/modal if not given')
    args.add_argument('--brief', action='store_true', help='only the counts, so that a builder does not learn the checks')
    args.add_argument('--only', default='', help='only checks with these words in their group and name')
    args.add_argument('--prove', action='store_true', help='check the emulator against what a live Neovim says is on its screen')
    args = args.parse_args()
    program = os.path.abspath(args.program or ROOT + '/target/release/modal')
    if not args.prove and not os.access(program, os.X_OK):
        # The phases before the terminal program run this too.
        print('no terminal program yet')
        sys.exit(bool(args.program))
    os.makedirs(ROOT + '/tmp/home', exist_ok=True)
    signal.signal(signal.SIGALRM, run.late)
    if args.prove:
        with tempfile.TemporaryDirectory(dir=ROOT + '/tmp') as dir:
            signal.alarm(run.WHOLE)
            sys.exit(bool(prove(dir)))
    count = {g: [0, 0] for g in SOURCES}
    for group, name, f in CHECKS:
        if args.only not in group + ' ' + name:
            continue
        dir = tempfile.mkdtemp(dir=ROOT + '/tmp')
        d, wrong = Desk(program, dir), None
        signal.alarm(run.WHOLE)
        try:
            f(d)
        except (Broken, OSError, subprocess.TimeoutExpired) as e:
            wrong = str(e) or repr(e)
        finally:
            signal.alarm(0)
            d.stop()
            for folder, _, _ in os.walk(dir):
                os.chmod(folder, 0o755)
            shutil.rmtree(dir)
        count[group][bool(wrong)] += 1
        if wrong and not args.brief:
            print('FAIL %s: %s: %s' % (group, name, wrong), flush=True)
    for group, (good, bad) in count.items():
        if good + bad:
            print('%-9s passed %3d failed %3d  (%s)' % (group, good, bad, SOURCES[group]))
    good, bad = (sum(c[i] for c in count.values()) for i in (0, 1))
    print('all       passed %3d failed %3d' % (good, bad))
    sys.exit(bool(bad))


if __name__ == '__main__':
    main()
