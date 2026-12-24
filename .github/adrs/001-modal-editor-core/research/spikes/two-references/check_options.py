"""Show that both editors report the same value for every option set in options.vim, and list what else differs."""
import re, subprocess, tempfile
from ref import CMD, ENV, HERE, TMP

names = set()
for line in open(HERE + '/../../../../../../check/options.vim'):
    m = re.match(r'(?:set|let &)\s*(.*)', line.strip())
    if m:
        body = re.sub(r'\\ ', '_', m.group(1))
        names |= {n for n in re.findall(r'(?:^|\s)(?:no)?([a-z]+)(?==|\s|$)', body if line.startswith('set') else body.split()[0])}


def dump(editor):
    with tempfile.NamedTemporaryFile(dir=TMP) as f:
        script = ('call writefile(map(filter(getcompletion("", "option"), {_, v -> exists("&" .. v)}), '
                  '{_, v -> v .. "=" .. string(eval("&" .. v))}), $OUT) | qall!')
        quiet = ['--headless'] if editor == 'nvim' else ['--not-a-term', '-T', 'dumb']
        cmd = [c for c in CMD[editor] if not c.endswith('harness.vim')]
        del cmd[len(cmd) - cmd[::-1].index('-S') - 1]
        subprocess.run(cmd + quiet + ['-c', script], env=dict(ENV, OUT=f.name), stdin=subprocess.DEVNULL,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=10)
        return dict(l.rstrip('\n').split('=', 1) for l in open(f.name))


a, b = dump('nvim'), dump('vim')
same = [n for n in a if a[n] == b.get(n)]
spelled = [n for n in a if n in names or 'no' + n in names]
print('spelled out and reported by both:', len([n for n in spelled if n in b]))
print('spelled out and different:', {n: (a[n], b.get(n)) for n in spelled if a[n] != b.get(n)})
print('spelled but unknown to Neovim:', sorted(n for n in names if n not in a and n not in b))
print('in both, not spelled out, different:', sorted(n for n in a if n in b and a[n] != b[n] and n not in spelled))
print('only Neovim:', ' '.join(sorted(set(a) - set(b))))
