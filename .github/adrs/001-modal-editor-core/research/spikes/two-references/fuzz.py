"""Fresh random cases, one family per version 1 intent, typed into both editors. Usage: python3 fuzz.py [cases per family] [seed]"""
import collections, concurrent.futures, json, random, re, sys, time
from ref import TMP, ask, diff

E, CR, CV = '\x1b', '\r', '\x16'
# No z, k, colon or bang in text or typed words: text can be run as keys by a macro.
WORDS = ['foo', 'bar', 'one', 'two', 'a', 'x', 'Tea', 'été', 'foo_bar', 'x1', '007', '-12', '0x1f', '9', 'a.b', 'I', '漢字', '...', '->', 'end.', 'so?']
LINES = ['', '', '   ', '\tif (a) {', '\t}', '{', '}', '(a (b c) d)', '[x, [y, w]]', '{ a { b } c }', 'say "hi there" and "bye"', "it's 'a b' c",
         '<a><b>foo</b> bar</a>', '<p x="1">one', 'two</p>', 'One two.  Three four?  Five.', 'foo foo foo', 'aXbXcX', '    indented line',
         '\t\ttabbed\tin\tside', 'a very long line ' * 6 + 'end', 'x', 'ab', '/* note */', '- item', '"a \\" b"', 'trailing   ', 'e\N{COMBINING ACUTE ACCENT}a']
PATS = ['foo', 'o', 'a', '\\<', '\\w\\+', '^', '$', '[a-c]', 'b\\|o', '\\(o\\)\\1', 'x*', '\\s\\+', '\\u', '.', '\\v(a|b)+', '\\d\\+', 'o\\{2}', 'f\\zso', 'foo\\ze ', '\\cFOO', '\\Vb.', 'none', 'a\\n', '\\(a\\)\\@<=b', 'o\\=', '[^ ]*$', '~', '\\%[bar]']
REPS = ['', 'X', '&&', '\\0-', '\\u&', '\\U&x\\Ey', '\\1', 'a\\rb', '\\n', '~', 'new', '<&>', '\\=submatch(0)', '\\t', '\\l&']


def text(r):
    return ''.join((r.choice(LINES) if r.random() < .55 else r.choice(['', '', '  ']) + ' '.join(r.choices(WORDS, k=r.randint(1, 6)))) + '\n'
                   for _ in range(40 if r.random() < .04 else r.randint(1, 8)))


def cnt(r, p=.25):
    return str(r.choice([1, 2, 2, 3, 3, 4, 5, 10])) if r.random() < p else ''


def find(r):
    return r.choice('fFtT') + r.choice('abeox. "(,1é')


def search(r):
    return r.choice('//?') + r.choice(PATS).replace('?', '') + r.choice([''] * 5 + ['/e', '/s+1', '/+1', '/b-1', '/-1', '/e-1', '/;/a']) + CR


def motion(r):
    k = r.random()
    if k < .13: return find(r)
    if k < .2: return r.choice(';,')
    if k < .24: return search(r)
    if k < .28: return r.choice(['n', 'N', '*', '#', 'g*', 'g#'])
    if k < .32: return r.choice("'`") + r.choice('ab[]<>.^' + "'`")
    return r.choice('h l w w W b B e e E ( ) { } j j k k + - _ 0 ^ $ $ % G H M L | go ge gE gg g_ gj gk g0 g^ g$ gm gM [( ]) [{ ]} [[ ]] [] ][ ]\' [\' ]` [` \r \x08 \x0e \x10'.split(' ') + [' '])


def obj(r):
    return r.choice('ia') + r.choice('wwWspp"\'`()b[]{}B<>tt')


def reg(r, p=.2):
    return '"' + r.choice('aabbABcx123459-_"/.') if r.random() < p else ''


def ins(r, plain=.5):
    s = ''
    for _ in range(r.randint(1, 4)):
        s += r.choice(['foo', 'x', 'ab c', ' ', 'été', '1', '(b)', 'one two']) if r.random() < plain else r.choice(
            ['\x08', '\x08', '\x17', '\x15', '\x14', '\x04', '\r', '\t', '0\x04', '^\x04', '\x12a', '\x12"', '\x12-', '\x12\x0fa', '\x12\x12a', '\x12\x10a',
             '\x01', '\x05', '\x19', CV + '065', CV + 'u' + '00e9', CV + '\t', CV + 'x41', '\x0be:', '\x0fD', '\x0fw', '\x0fb', '\x0f0', '\x0fu', '\x0fp', '\x0f2x', '\x07u', '\x07j', '\x07\x0b'])
    return s


OPS = ['d', 'd', 'd', 'c', 'y', '>', '<', '=', 'gu', 'gU', 'g~', 'g?', 'gq', 'gw', 'gJ', 'J']


def operator(r, target=None):
    op = r.choice(OPS)
    if op in ('J', 'gJ'):
        return cnt(r) + op
    pre = reg(r) + cnt(r) if r.random() < .5 else cnt(r) + reg(r)
    if target is None:
        target = r.choice([lambda: op[-1], lambda: motion(r), lambda: motion(r), lambda: obj(r), lambda: r.choice(['v', 'V', CV]) + motion(r)])()
    s = pre + op + cnt(r) + target
    return s + (ins(r, .8) + E if op == 'c' else '')


def simple(r):
    k = r.random()
    if k < .5: return reg(r) + cnt(r) + r.choice(['x', 'X', 'D', '~', 'J', 'p', 'P', 'gp', 'gP', ']p', '[p', 'Y', 'yy', 'dd', '\x01', '\x18'])
    if k < .62: return cnt(r) + 'r' + r.choice(['x', 'é', '\r', '\t', '1'])
    if k < .7: return reg(r) + cnt(r) + r.choice(['C', 's', 'S', 'cc']) + ins(r, .9) + E
    return insert(r, .9)


def insert(r, plain=.5):
    return cnt(r) + r.choice(['i', 'a', 'I', 'A', 'o', 'O', 'gi', 'gI', 'R', 'R', 'gR']) + ins(r, plain) + E


def visual(r, mode=None):
    s = r.choice(['v', 'V', CV, CV]) if mode is None else mode
    if r.random() < .08: s = 'gv'
    for _ in range(r.randint(1, 3)):
        s += r.choice([lambda: cnt(r) + motion(r), lambda: r.choice('jjl$ew') , lambda: r.choice('oO'), lambda: cnt(r) + obj(r), lambda: r.choice(['v', 'V', CV])])() if r.random() < .5 else cnt(r) + r.choice('jjlw$')
    k = r.random()
    if k < .3: return s + r.choice(['I', 'A', '$A', 'c', 's', 'C', 'R', 'S']) + ins(r, .85) + E
    if k < .4: return s + 'r' + r.choice(['x', 'é', '\r'])
    if k < .45: return s + r.choice([E, 'gn', ':s/a/X/g' + CR, '*', '#'])
    return s + reg(r) + cnt(r, .15) + r.choice(['d', 'x', 'y', 'y', 'p', 'P', '~', 'u', 'U', 'J', 'gJ', '>', '<', '=', 'D', 'X', 'Y', 'g?', 'gq', '\x01', '\x18', 'g\x01', 'g\x18', 'gw'])


def subst(r):
    k = r.random()
    if k < .2: return r.choice(['&', 'g&', ':&&' + CR, ':s' + CR, ':~' + CR, ':%&g' + CR, ':s g' + CR])
    rng = r.choice(['', '%', '%', '.,$', '1,3', ".,+1", "'a,'b", '2', '/o/', "'<,'>", '$', '?a?,.'])
    flags = r.choice(['', 'g', 'g', 'i', 'I', 'n', 'gi', 'e', 'c', 'gc', 'r', 'g 2', '&'])
    sep = r.choice('///#,')
    pat = r.choice(PATS + [''])
    if sep in pat: sep = '/'
    s = ':' + rng + 's' + sep + pat + sep + r.choice(REPS) + sep + flags + CR
    return s + (''.join(r.choice('yynnalq') for _ in range(r.randint(1, 4))) + E if 'c' in flags else '')


def anything(r):
    return r.choice([lambda: cnt(r) + motion(r), lambda: operator(r), lambda: simple(r)])()


def macro(r):
    n = r.choice('ab')
    body = ''.join(r.choice([anything, simple, lambda r: 'j', lambda r: '0', lambda r: 'w'])(r) for _ in range(r.randint(1, 3)))
    s = 'q' + n + body + 'q' + cnt(r, .5) + '@' + n
    k = r.random()
    if k < .2: s += cnt(r) + '@@'
    if .2 < k < .35: s += 'q' + n.upper() + anything(r) + 'q@' + n
    if .35 < k < .45: s += 'Vj@' + n
    if .45 < k < .55: s += '"' + n + 'p'
    if .55 < k < .65: s = 'iA1' + E + '0"ay$' + '@a' + E
    return s


FAMILY = {
    'motions': lambda r: cnt(r, .4) + motion(r),
    'find': lambda r: r.choice(['', 'd', 'y', 'v']) + cnt(r) + find(r) + r.choice([';', ',', '2;', 'd;', 'd,', 'c;x' + E]),
    'operators': lambda r: operator(r),
    'textobjects': lambda r: r.choice([lambda: operator(r, obj(r)), lambda: 'v' + cnt(r) + obj(r) + r.choice(['', obj(r)]) + r.choice('dyU')])(),
    'insert': lambda r: insert(r),
    'visual': lambda r: visual(r),
    'block': lambda r: visual(r, CV + r.choice(['j', '2j', 'jl', 'j$', '3jw'])),
    'registers': lambda r: r.choice([lambda: '"' + r.choice('abAB-1') + r.choice(['dd', 'yy', 'dw', 'yiw', 'x', 'D', 'd}', 'yj']), lambda: '"' + r.choice('abAB-123."/') + cnt(r) + r.choice(['p', 'P', 'gp', ']p']), lambda: 'dd', lambda: '"1p..'])(),
    'undo': lambda r: r.choice([lambda: simple(r) + cnt(r) + 'u', lambda: simple(r) + simple(r) + r.choice(['uu\x12', 'U', 'UU', 'Uu', '2u\x12\x12', 'g-', 'g-g+', '2ug+', 'u' + simple(r) + 'g-g-']), lambda: insert(r) + 'u'])(),
    'dot': lambda r: r.choice([operator, simple, insert, visual])(r) + r.choice(['', 'w', 'j', 'j0', 'u']) + r.choice(['', '2', '3']) + '.',
    'search': lambda r: r.choice(['', '', 'd', 'y', 'v']) + search(r) + r.choice(['', 'n', 'N', '2n', '//' + CR, '??' + CR, 'dn', 'cgnX' + E + '.', 'dgn', 'dgN', '*', '#', 'g*']),
    'substitute': lambda r: subst(r),
    'macros': lambda r: macro(r),
    'marks': lambda r: 'm' + r.choice('ab') + anything(r) + r.choice(['', 'd', 'y', 'v', '']) + r.choice("'`") + r.choice("aabb[]<>.^" + "'`"),
}


def case(family, r):
    keys = [r.choice(['', cnt(r, 1) + 'G', '3|', 'w', '2w', 'j', 'jw', '$', 'G$'])]
    for _ in range(r.randint(1, 3)):
        if r.random() < .5: keys.append(anything(r))
        keys.append(FAMILY[family](r))
    return text(r), [k for k in keys if k]


def both(t, keys):
    k = ''.join(keys).encode()
    a, b = ask('nvim', t, k), ask('vim', t, k)
    if a is None or b is None:
        # On a busy machine a timeout says little, so it gets a second look with more time.
        a, b = ask('nvim', t, k, timeout=40), ask('vim', t, k, timeout=40)
    return diff(a, b), a


NUMBERED = {'reg%d' % i for i in range(1, 10)} | {'regptr', 'reg"'}


def known(d, keys):
    """Differences recognised from what differs alone. They are counted, not shrunk."""
    if set(d) <= NUMBERED: return 'numbered registers after "x delete'
    if set(d) <= {"mark'"}: return 'jump mark only'
    if set(d) == {'undo', 'redo'} and '".' in keys: return 'put of an empty ". register'
    if set(d) == {'undo', 'redo'} and re.search('c\r[ynalq]', keys): return 'undo steps of :s with c'


def shrink(t, keys):
    """Drop keys, then lines, then characters, for as long as the editors still disagree in one of the same ways."""
    d = set(both(t, keys)[0])
    if not d: return None
    want = d - NUMBERED or d
    end = time.time() + 120
    bad = lambda t, k: time.time() < end and bool(want & set(both(t, k)[0]))
    keys, lines = list(''.join(keys)), t.splitlines(True)
    changed = True
    while changed:
        changed = False
        for size in (8, 4, 2, 1):
            i = 0
            while i < len(keys):
                k = keys[:i] + keys[i + size:]
                if bad(''.join(lines), k): keys, changed = k, True
                else: i += size
        for i in reversed(range(len(lines))):
            l = lines[:i] + lines[i + 1:]
            if l and bad(''.join(l), keys): lines, changed = l, True
        for i in range(len(lines)):
            for size in (16, 8, 4, 2, 1):
                j = 0
                while j < len(lines[i]) - 1:
                    l = lines[:i] + [lines[i][:j] + lines[i][min(j + size, len(lines[i]) - 1):]] + lines[i + 1:]
                    if bad(''.join(l), keys): lines, changed = l, True
                    else: j += size
    t = ''.join(lines)
    return t, ''.join(keys), both(t, keys)[0]


if __name__ == '__main__':
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 30
    seed = int(sys.argv[2]) if len(sys.argv) > 2 else random.randrange(10**9)
    r = random.Random(seed)
    cases = [(f, *case(f, r)) for f in FAMILY for _ in range(n)]
    start, stats, bad = time.time(), collections.defaultdict(collections.Counter), []
    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        for (f, t, keys), (d, a) in zip(cases, pool.map(lambda c: both(c[1], c[2]), cases)):
            s = stats[f]
            s['cases'] += 1
            s['pending'] += bool(a) and a[b'mode'] == b"'pending'"
            s['changed'] += bool(a) and a.get(b'undo', b'[]') != b'[]'
            if d:
                s['differ'] += 1
                bad.append((f, t, keys, d))
        print('seed', seed, 'seconds', round(time.time() - start), flush=True)
        for f, s in stats.items():
            print('%-12s %5d cases %5d changed text %4d pending %4d differ' % (f, s['cases'], s['changed'], s['pending'], s['differ']))
        total = sum(s['cases'] for s in stats.values())
        print('agree %d of %d = %.2f%%' % (total - len(bad), total, 100 - 100 * len(bad) / total), flush=True)
        print('recognised:', dict(collections.Counter(known(b[3], ''.join(b[2])) for b in bad)), flush=True)
        bad = [b for b in bad if not known(b[3], ''.join(b[2]))]
        with open(TMP + '/diffs-%d.jsonl' % seed, 'w') as out:
            jobs = {pool.submit(shrink, b[1], b[2]): b for b in bad}
            for job in concurrent.futures.as_completed(jobs):
                (f, t, keys, d), small = jobs[job], job.result()
                out.write(json.dumps(dict(family=f, text=t, keys=''.join(keys), diff=d, small=small)) + '\n')
                print(f, 'FLAKY' if small is None else '%r %r %s' % small, flush=True)
