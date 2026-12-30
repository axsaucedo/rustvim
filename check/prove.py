"""Checks the checker: Neovim against itself in any order, an engine that does nothing, and faults planted behind the protocol."""
import multiprocessing, random, sys, time
import check, gen, nvim
from compare import Engine, compare, show

N = int(sys.argv[1]) if len(sys.argv) > 1 else 2000
SEED = sys.argv[2] if len(sys.argv) > 2 else "%08x" % random.SystemRandom().getrandbits(32)
ROWS = gen.rows()
BEHIND = [sys.executable, nvim.HERE + "/nvim.py"]


def seeded(seed):
    """A worker process starts from the file again and would draw its own seed."""
    global SEED
    SEED = seed


def make(i):
    c = gen.case(SEED, i, ROWS[i % len(ROWS)], 4)
    return c["text"], gen.plain(c["before"] + c["focus"] + c["after"])


def answers(order): return {i: nvim.ask(*make(i)) for i in order}


def fresh(ids):
    ed, out = nvim.Nvim(fresh=True), {}
    for i in ids:
        try: out[i] = nvim.run(ed, *make(i))[0]
        except nvim.Timeout: out[i] = None
    ed.close()
    return out


def against(a, b):
    """How many of the cases that both answered agree, and those that do not. None at all is no answer."""
    ids = [i for i in b if b[i] and "states" in a[i]]
    return len(ids), [(i, d) for i in ids for d in [compare(a[i], b[i])] if d]


def report(what, total, wrong, ok):
    ok = ok and total > 0
    print("%s  %s: %d of %d agree" % ("ok   " if ok else "FAILS", what, total - len(wrong), total), flush=True)
    if not ok:
        for i, d in wrong[:10]: print("       text %s keys %s: %s" % (nvim.esc(make(i)[0]), make(i)[1], show(d)))
    return ok


if __name__ == "__main__":
    print("seed %s, %d cases over all %d rows" % (SEED, N, len(ROWS)), flush=True)
    start, good = time.time(), []
    with multiprocessing.Pool(check.JOBS, seeded, [SEED]) as pool:
        mixed = random.sample(range(N), N)
        one, two = pool.map(answers, [range(N), mixed], 1)
        endless = sum("runaway" in a for a in one.values())
        total, wrong = against(one, {i: a.get("states") for i, a in two.items()})
        good.append(report("Neovim against itself, in order and shuffled (%d cases never end)" % endless, total, wrong, not wrong and endless < N / 100))
        some = random.sample(range(N), min(N, 200))
        a, b = pool.map(fresh, [some[::2], some[1::2]], 1)
        total, wrong = against(one, {**a, **b})
        good.append(report("the kept Neovim against a new one for each case", total, wrong, not wrong))
        pool.close(); pool.join()
    # An engine that holds text and nothing else, made from Neovim's answer to no keys at all.
    idle = {i: [nvim.ask(make(i)[0], "")["states"][0]] for i in range(300)}
    total, wrong = against(one, idle)
    good.append(report("an engine that does nothing (it must fail nearly always)", total, wrong, len(wrong) > 0.8 * total))
    # The same path as the engine's: protocol, escapes, walk of undo. Cases that need a new Neovim are not for the kept one behind it.
    ids = [i for i in range(150) if "states" in one[i] and not nvim.NEEDS_NEW.search(make(i)[1])]
    for fault in ("", "register", "key", "newline", "cursor"):
        e = Engine(BEHIND + [fault]); got = {}
        for i in ids:
            s = e.ask(*make(i), one[i]["walk"])
            if not any(nvim.OLD in v for x in s for v in x.values()): got[i] = s
        e.close()
        total, wrong = against(one, got)
        names = {"register": "a linewise register called charwise", "key": "the third key swallowed", "newline": "a lost final newline", "cursor": "a cursor one to the right"}
        good.append(report("planted: " + names[fault] + " (it must be caught)" if fault else "Neovim behind the protocol, no fault", total, wrong, bool(wrong) == bool(fault)))
    nvim.close()
    print("%d s" % (time.time() - start))
    sys.exit(not all(good))
