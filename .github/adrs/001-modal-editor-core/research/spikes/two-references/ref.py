"""Ask Vim and Neovim what a key sequence does. One fresh process per case, so nothing leaks."""
import fcntl, os, pty, re, select, struct, subprocess, sys, tempfile, termios, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = subprocess.check_output(['git', '-C', HERE, 'rev-parse', '--show-toplevel'], text=True).strip()
TMP = os.path.join(ROOT, 'tmp')
os.makedirs(TMP + '/home', exist_ok=True)
ENV = dict(PATH='/usr/bin:/bin', LC_ALL='en_US.UTF-8', TERM='dumb', HOME=TMP + '/home',
           **{'XDG_%s_HOME' % n: TMP + '/home/' + n for n in ('CONFIG', 'DATA', 'STATE', 'CACHE')})
SETUP = ['-S', HERE + '/../../../../../../check/options.vim', '-S', HERE + '/harness.vim', '--cmd', 'set nomodeline']
CMD = {
    'nvim': ['/opt/homebrew/bin/nvim', '-u', 'NONE', '-i', 'NONE', '-n'] + SETUP,
    'vim': ['/usr/bin/vim', '-Nu', 'NONE', '-i', 'NONE', '-n'] + SETUP,
}
# The request nvim_ui_attach(80, 24, {}). With no screen at all Neovim sleeps for a second after an error, and the keys pile up.
ATTACH = b'\x94\x00\x01\xaenvim_ui_attach\x93\x50\x18\x80'
# Three Esc leave any mode or prompt before the undo walk.
TAIL = b'\x1f\x1b\x1b\x1b\x1e'


def parse(path):
    if not os.path.exists(path):
        return None
    with open(path, 'rb') as f:
        # Both editors record a stray internal key after f, t and the like in a macro. It is not something anyone typed.
        data = re.sub(rb'\x80\xfd.', b'', f.read())
    return dict(line.split(b' ', 1) for line in data.split(b'\n')[:-1])


def ask(editor, text, keys, route='', extra=(), timeout=10):
    """State after typing keys (bytes) into a file holding text (str). None means it never finished.

    Routes: input (nvim_input, Neovim only), feed (feedkeys with t), pty (a real terminal).
    Two routes are here to show that they are wrong: script (-s) and burst (all keys at once).
    """
    route = route or ('input' if editor == 'nvim' else 'feed')
    with tempfile.TemporaryDirectory(dir=TMP) as d:
        with open(d + '/text', 'w', newline='') as f:
            f.write(text)
        out = d + '/out'
        env = dict(ENV, OUT=out)
        if route == 'pty':
            return ask_pty(CMD[editor] + list(extra) + ['text'], env, d, keys, out, timeout)
        with open(d + '/keys', 'wb') as f:
            f.write(keys + TAIL)
        quiet = ['--embed'] if editor == 'nvim' else ['--not-a-term', '-T', 'dumb']
        try:
            script = ['-s', 'keys'] if route == 'script' else []
            env['ROUTE'] = '' if script else route
            job = subprocess.Popen(CMD[editor] + quiet + list(extra) + script + ['text'], cwd=d, env=env,
                                   stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            if editor == 'nvim':
                job.stdin.write(ATTACH)
                job.stdin.flush()
            job.wait(timeout)
        except subprocess.TimeoutExpired:
            return None
        finally:
            job.kill()
            job.wait()
            job.stdin.close()
        return parse(out)


def ask_pty(cmd, env, cwd, keys, out, timeout):
    pid, fd = pty.fork()
    if pid == 0:
        os.chdir(cwd)
        os.execve(cmd[0], cmd, dict(env, TERM='xterm-256color'))
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack('HHHH', 24, 80, 0, 0))

    def drain(seconds):
        end = time.time() + seconds
        while time.time() < end:
            if select.select([fd], [], [], 0.005)[0]:
                try:
                    os.read(fd, 65536)
                except OSError:
                    return
    try:
        # Keys sent before the editor has put the terminal in raw mode are lost or changed, CTRL-V above all.
        drain(2)
        i = 0
        while i < len(keys + TAIL):
            # A character of several bytes goes in one write. An Esc needs the pause after it, or it starts an escape sequence.
            c = (keys + TAIL)[i]
            n = 1 if c < 0xc0 else 2 if c < 0xe0 else 3
            chunk = (keys + TAIL)[i:i + n]
            os.write(fd, chunk)
            drain(0.12 if chunk == b'\x1b' else 0.012)
            i += n
        end = time.time() + timeout
        while time.time() < end and not os.path.exists(out):
            drain(0.02)
        drain(0.1)
    except OSError:
        pass
    finally:
        try:
            os.kill(pid, 9)
        except ProcessLookupError:
            pass
        os.waitpid(pid, 0)
        os.close(fd)
    return parse(out)


def diff(a, b):
    if a is None or b is None:
        return [] if a is b else ['timeout']
    if a[b'mode'] != b[b'mode']:
        return ['mode']
    return [k.decode() for k in a if a[k] != b.get(k)] + [k.decode() for k in b if k not in a]


if __name__ == '__main__':
    # python3 ref.py 'text' 'keys with \\x1b escapes' [input|feed|pty|script|burst]
    text, keys = (a.encode('latin1', 'backslashreplace').decode('unicode_escape') for a in sys.argv[1:3])
    keys = keys.encode()
    route = sys.argv[3] if len(sys.argv) > 3 else ''
    a, b = ask('nvim', text, keys, route), ask('vim', text, keys, route)
    show = [k.decode() for k in a or {}] if '-v' in sys.argv else ['mode', 'text', 'cursor', 'undo'] + diff(a, b)
    for k in dict.fromkeys(show):
        for name, s in (('nvim', a), ('vim', b)):
            print('%-10s %-5s %s' % (k, name, (s or {}).get(k.encode(), b'-').decode('utf-8', 'backslashreplace')))
    print('DIFF', diff(a, b))
