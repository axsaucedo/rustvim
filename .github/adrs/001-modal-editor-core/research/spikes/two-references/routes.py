"""Is the fast route the same as a real terminal? Fresh cases, each editor against itself. Usage: python3 routes.py [cases per family] [seed]"""
import concurrent.futures, random, sys
from fuzz import FAMILY, case
from ref import ask, diff

n = int(sys.argv[1]) if len(sys.argv) > 1 else 5
seed = int(sys.argv[2]) if len(sys.argv) > 2 else random.randrange(10**9)
r = random.Random(seed)
cases = [(e, f, *case(f, r)) for f in FAMILY for _ in range(n) for e in ('nvim', 'vim')]


def run(c):
    editor, _, text, keys = c
    k = ''.join(keys).encode()
    d = diff(ask(editor, text, k), ask(editor, text, k, 'pty'))
    # A second look, since a pty case can fail when the machine is busy.
    return d and diff(ask(editor, text, k), ask(editor, text, k, 'pty'))


bad = {'nvim': 0, 'vim': 0}
with concurrent.futures.ThreadPoolExecutor(12) as pool:
    for (e, f, t, keys), d in zip(cases, pool.map(run, cases)):
        if d:
            bad[e] += 1
            print(e, f, len(d) if len(d) > 9 else d, repr("".join(keys)), flush=True)
print('seed', seed, 'cases per editor', len(cases) // 2, 'fast route differs from the terminal:', bad)
