"""Does each editor give the same answer twice? Usage: python3 steady.py [cases per family] [seed]"""
import concurrent.futures, random, sys
from fuzz import FAMILY, case
from ref import ask, diff

n, seed = int(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else random.randrange(10**9)
r = random.Random(seed)
cases = [(e, *case(f, r)) for f in FAMILY for _ in range(n) for e in ('nvim', 'vim')]
bad = {'nvim': 0, 'vim': 0}
with concurrent.futures.ThreadPoolExecutor(2) as pool:
    for (e, t, keys), d in zip(cases, pool.map(lambda c: diff(*(ask(c[0], c[1], ''.join(c[2]).encode()) for _ in 'ab')), cases)):
        if d:
            bad[e] += 1
            print(e, repr(t), repr(''.join(keys)), d if len(d) < 9 else len(d), flush=True)
print('seed', seed, 'cases per editor', len(cases) // 2, 'unsteady:', bad)
