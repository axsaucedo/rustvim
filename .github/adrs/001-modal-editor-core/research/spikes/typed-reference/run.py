"""Record the answers of one route, compare two recordings, measure what the cases really do.

run.py record ROUTE SEED N [JOBS [FAMILY]]   routes:
  rpc again      a fresh process for each case, one key at a time
  burst polled   all keys in one nvim_input; one key at a time with nvim_get_mode after each
  normal strict  all keys through "silent! normal!"; the same without silent!
  nopreview noincsearch   as rpc, with inccommand off; with incsearch off too
  pty slowpty blindpty plainpty   a terminal, waiting for idle between keys; the same but slow; at a fixed pace; that with no option set
  shared shuffled bare            one process for many cases with the reset recipe; in another order; with only a new buffer
  primed primedshuffled primedfresh   the recipe and typed priming: one process, another order, a fresh process for each
  without        as primed, the case without its focus command
run.py compare SEED A B [show]
run.py shrink SEED A B CASE...
run.py patient SEED ROUTE GAP                 type the cases that differ again, GAP seconds between keys
run.py tally SEED N                           why :normal! differs, needs the routes rpc and normal
run.py leaks
run.py effect SEED                            needs the routes primed and without
"""
import collections, json, os, random, re, sys, time
from concurrent.futures import ProcessPoolExecutor
import gen, ref


LONG = ("shared", "bare", "shuffled", "primed", "primedshuffled", "without")  # one process for a long run of cases


def path(seed, route): return "%s/%s-%s.json" % (ref.TMP, seed, route)


def without(c):
    """The same case without its focus command."""
    return "".join(k for j, (_, k) in enumerate(c["cmds"]) if j != c["at"])


def polled(text, keys, extra):
    """The mistake to avoid: nvim_get_mode after each key."""
    return ref.fresh(text, extra, lambda rpc: [ref.settle(rpc, ref.raw(t) if t.startswith("<C-") else t) for t in ref.tokens(keys)][-1])


def primedfresh(text, keys, extra):
    s = ref.Shared(True, True)
    try: return s.case(text, keys, extra)
    finally: s.close()


def work_one(route):
    if route == "slowpty": return lambda t, k, x: ref.pty_case(t, k, x, 0.4, 0.03)
    if route == "blindpty": return lambda t, k, x: ref.pty_case(t, k, x, 0.2, 0.02, False)
    if route == "polled": return polled
    if route == "primedfresh": return primedfresh
    if route == "strict": return lambda t, k, x: ref.normal_case(t, k, x, "")
    if route == "nopreview": return lambda t, k, x: ref.rpc_case(t, k, x, ref.QUIET + "set inccommand= | ")
    if route == "noincsearch": return lambda t, k, x: ref.rpc_case(t, k, x, ref.QUIET + "set inccommand= noincsearch | ")
    if route == "plainpty": return lambda t, k, x: ref.pty_case(t, k, x, 0.2, 0.02, False, "")
    return getattr(ref, ("rpc" if route == "again" else route) + "_case")


def work(job):
    route, seed, ids = job
    out, shared = {}, None
    if route in LONG: shared = ref.Shared(route != "bare", route.startswith("primed") or route == "without")
    for i in ids:
        c = gen.case(seed, i); t, k = c["text"], c["keys"]
        if route == "without":
            k = without(c)
            out[i] = shared.case(t, k, True) if k else None
        elif shared: out[i] = shared.case(t, k, True)
        else: out[i] = work_one(route)(t, k, True)
    if shared: shared.close()
    return out


def record(route, seed, ids, jobs):
    ids = list(ids)
    if route.endswith("shuffled"): random.Random(1).shuffle(ids)
    # A shared process gets a long unbroken run of cases, since leaks are what it is there to show.
    size = -(-len(ids) // jobs) if route in LONG else 20
    out, start = {}, time.time()
    with ProcessPoolExecutor(jobs) as pool:
        for part in pool.map(work, [(route, seed, ids[a:a + size]) for a in range(0, len(ids), size)]): out.update(part)
    took = time.time() - start
    print("%-8s %d cases in %.0f s, %.0f a second with %d jobs; pending %d, timeout %d, gone %d" % (
        route, len(ids), took, len(ids) / took, jobs, *(sum(bool(v and v.get(k)) for v in out.values()) for k in ("pending", "timeout", "gone"))))
    return {str(k): v for k, v in out.items()}


def load(seed, route): return json.load(open(path(seed, route)))


def compare(seed, a, b, show=0):
    A, B = load(seed, a), load(seed, b)
    ids = [i for i in A if i in B]
    # JSON turns an empty map into a list, so the comparison goes through ref.diff.
    bad = {i: d for i in ids if (d := ref.diff(A[i], B[i]))}
    core = {i: [x for x in d if not x.startswith("extra:")] for i, d in bad.items()}
    core = {i: d for i, d in core.items() if d}
    print("%s against %s: %d cases, %d differ in the compared state, %d only in the extra state" % (a, b, len(ids), len(core), len(bad) - len(core)))
    print("  parts:", collections.Counter(x for d in bad.values() for x in d).most_common(20))
    fam = collections.Counter(gen.case(seed, int(i))["focus"] for i in core)
    print("  focus family:", dict(fam))
    for i in list(core)[:show]: print("  ", i, core[i], repr(gen.case(seed, int(i))["keys"]))
    return core


def why(keys, parts):
    """Why :normal! answers differently, read off the shortest form of a case."""
    if any(re.match("regs:[a-d]$", p) for p in parts) and "q" in keys: return "q records nothing inside :normal!"
    if re.search(r"[vV*#&YQ]|<C-v>|<C-[wu]>", keys) and not re.search("u$|g-|undo", keys): return "has a Visual or mapped key (* # & Y @, insert CTRL-W CTRL-U), and :normal! skips mappings"
    if re.search(r"u|U|g-|g\+|<C-r>$|redo", keys): return "undo"
    return '":' if '":' in keys else "other: " + keys


def tally(seed, n):
    A, B = load(seed, "rpc"), load(seed, "normal")
    ids = [int(i) for i in A if "timeout" not in A[i] and "timeout" not in B[i]
           and A[i]["mode"] == "n" and not A[i]["pending"] and not A[i]["recording"] and {"text", "cursor"} & set(ref.diff(A[i], B[i]))]
    with ProcessPoolExecutor(2) as pool: got = list(pool.map(shrink, [seed] * n, ids[:n], ["rpc"] * n, ["normal"] * n, [True] * n))
    print("%d of %d cases end in Normal mode with another text or cursor; the first %d in short form:" % (len(ids), len(A), n))
    for k, v in collections.Counter(why(*g) for g in got if g).most_common(): print("  %4d %s" % (v, k))


def shrink(seed, i, a, b, quiet=False):
    """Drop keys, then lines, while the two routes still differ in the compared state."""
    f = {r: work_one(r) for r in (a, b)}
    c = gen.case(seed, i); keys, text = ref.tokens(c["keys"]), c["text"]
    def diffs(k, t):
        d = ref.diff(f[a](t, "".join(k), True), f[b](t, "".join(k), True)) if k and t else []
        return [x for x in d if not x.startswith("extra:")]
    found = diffs(keys, text)
    if not found: return None if quiet else print(i, "does not differ again")
    # Follow one part, the gravest, or the search slides to some other small difference.
    part_ = next((p for p in ("text", "undo", "cursor", "pending") if p in found), found[-1])
    def bad(k, t):
        d = diffs(k, t)
        return part_ in d and all(p in found for p in ("mode", "pending", "recording") if p in d)
    for part in ("keys", "text"):
        size = max(1, len(keys if part == "keys" else text) // 2)
        while size:
            j = 0
            while j < len(keys if part == "keys" else text):
                k = keys[:j] + keys[j + size:] if part == "keys" else keys
                t = text[:j] + text[j + size:] if part == "text" else text
                if bad(k, t): keys, text = k, t
                else: j += size
            size //= 2
    if quiet: return "".join(keys), diffs(keys, text)
    print(i, repr("".join(keys)), text, diffs(keys, text))


LEAKS = [("register", '"ayw', '"ap'), ("small delete", "x", '"-p'), ("last change", "x", "."), ("last insert", "ihi<Esc>", '".p'), ("last insert, CTRL-A", "ihi<Esc>", "i<C-a><Esc>"),
         ("last f", "fo", ";"), ("last search", "/o<CR>", "n"), ("search direction", "?o<CR>", "/a<CR>:let @/='o'<CR>n"), ("search offset", "/o/e<CR>", "//<CR>"), ("last substitute", ":s/o/0/<CR>", "&"),
         ("substitute string", ":s/o/0/<CR>", ":s/a/~/<CR>"), ("last macro", "qaxq@a", "@@"), ("last command line", ":s/o/0/<CR>", "@:"), ("command line register", ":s/o/0/<CR>", '":p'), ("visual area", "vjd", "gv"),
         ("visual size", "vlld", "1vd"), ("last insert place", "3lix<Esc>", "gix<Esc>"), ("undo", "x", "u"), ("line undo", "x", "U"), ("mark", "ma", "j`a"), ("jump mark", "Gw", "'' "), ("jump list", "Ggg", "<C-o>"),
         ("change list", "jx", "g;"), ("wanted column", "$", "j"), ("recording", "qax", "q"), ("insert mode", "ix", "x"), ("visual mode", "vj", "x"), ("pending", "2d", "w"), ("virtual replace", "gRab<Esc>", "Rxy<Esc>"), ("history", ":s/o/0/<CR>", ":<Up><CR>")]


def leaks():
    """One case leaves something behind, the next one asks for it. The answer must be that of a fresh process."""
    t = ["foo boa one", "two oak", "three"]
    for name, first, then in LEAKS:
        want, got = ref.rpc_case(t, then, True), {}
        for full in (False, True):
            s = ref.Shared(full); s.case(t, first); got[full] = ref.diff(want, s.case(t, then, True)); s.close()
        print("%-22s new buffer only: %-8s with the recipe: %s" % (name, "leaks" if got[False] else "clean", " ".join(got[True]) or "clean"))


def one_patient(seed, i, gap, options):
    c = gen.case(seed, i)
    d = ref.diff(load(seed, "rpc")[str(i)], ref.pty_case(c["text"], c["keys"], True, gap, gap, False, options))
    return i, [x for x in d if not x.startswith("extra:")]


def patient(seed, route, gap):
    """Type the cases that differ again, waiting longer than any pause between two keys."""
    A, B = load(seed, "rpc"), load(seed, route)
    ids = [int(i) for i in B if [x for x in ref.diff(A[i], B[i]) if not x.startswith("extra:")]]
    n = len(ids)
    with ProcessPoolExecutor(2) as pool: got = list(pool.map(one_patient, [seed] * n, ids, [gap] * n, ["" if route == "plainpty" else ref.QUIET] * n))
    left = [g for g in got if g[1]]
    print("%s: %d cases differ, %d still do with %.1f s between keys" % (route, n, len(left), gap))
    for i, d in left: print("  ", i, d[:6], repr(gen.case(seed, i)["keys"]))


def effect(seed):
    A, B = load(seed, "primed"), load(seed, "without")
    all_, did, text = collections.Counter(), collections.Counter(), collections.Counter()
    for i in A:
        c = gen.case(seed, int(i))
        if c["keys"] != "".join(k for _, k in c["cmds"]) or "timeout" in A[i]: continue
        all_[c["focus"]] += 1
        b = B[i] or {}
        did[c["focus"]] += bool([d for d in ref.diff(A[i], b) if not d.startswith("extra:")])
        text[c["focus"]] += A[i].get("text") != b.get("text", c["text"])
    print("family: cases not cut short, cases where the command changes the compared state, cases where it changes the final text")
    for f in gen.NAMES: print("  %-11s %5d %5d %5d" % (f, all_[f], did[f], text[f]))


if __name__ == "__main__":
    os.makedirs(ref.TMP, exist_ok=True)
    cmd, *a = sys.argv[1:]
    if cmd == "record":
        ids = [i for i in range(int(a[2])) if len(a) < 5 or gen.NAMES[i % len(gen.NAMES)] == a[4]]
        out = record(a[0], a[1], ids, int(a[3]) if len(a) > 3 else 2)
        json.dump(out, open(path(a[1], a[0]), "w"))
    elif cmd == "patient": patient(a[0], a[1], float(a[2]))
    elif cmd == "tally": tally(a[0], int(a[1]))
    elif cmd == "leaks": leaks()
    elif cmd == "shrink":
        for i in a[3:]: shrink(a[0], int(i), a[1], a[2])
    elif cmd == "compare": compare(a[0], a[1], a[2], int(a[3]) if len(a) > 3 else 0)
    else: effect(a[0])
