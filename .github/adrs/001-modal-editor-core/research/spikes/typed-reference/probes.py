"""Smaller questions, each printed with its count: stale answers, reads in the middle, the undo walk, scrolling, long input, CTRL-C."""
import collections, random, sys
from concurrent.futures import ProcessPoolExecutor
import gen, ref

SEED = "probes"


def barrier():
    n = ref.Embedded(["abc"] * 5); r = n.rpc
    together = answered = overtaken = 0
    for _ in range(5000):
        for one_write in (True, False):
            ref.settle(r, "f")  # now nvim waits for the character to find
            if one_write:
                a, b = r.send(("nvim_input", "x"), ("nvim_get_mode",)); r.get(a)
                together += r.get(b)["blocking"]
                r.lua("return 1")
            else: answered += ref.settle(r, "x")
    n.close()
    n = ref.Embedded([""]); r = n.rpc
    for i in range(5000):
        a, m, t = r.send(("nvim_input", "ccab<Esc>rx" if i % 2 else "ccpq<Esc>ry"), ("nvim_get_mode",), ("nvim_buf_get_lines", 0, 0, 1, True)); r.get(a)
        overtaken += r.get(m)["blocking"] or r.get(t) != ["ax" if i % 2 else "py"]
    print("nvim blocked, key and nvim_get_mode in one write: %d of 5000 answers are stale" % together)
    print("nvim blocked, nvim_get_mode sent after the answer to nvim_input: %d of 5000 are stale" % answered)
    print("nvim idle, keys and reads in one write: %d of 5000 reads come too early" % overtaken)
    n.close()
    n = ref.Embedded(["a"]); r = n.rpc
    k = "ix<Esc>" * 3000
    took = r.call("nvim_input", k)
    print("long input: %d bytes sent, %d taken, %d characters inserted" % (len(k), took, len(r.call("nvim_buf_get_lines", 0, 0, 1, True)[0]) - 1))
    n.close()
    n = ref.Embedded(["a"]); r = n.rpc
    r.call("nvim_input", "ixyz<Esc>ofoo<C-c>obar<Esc>")
    print("ixyz<Esc>ofoo<C-c>obar<Esc> in one nvim_input on the line a gives", r.call("nvim_buf_get_lines", 0, 0, -1, True))
    n.close()
    n = ref.Embedded(["a"]); r = n.rpc
    try: ref.settle(r, "qaA.<Esc>@aq@a", 1); print("the endless macro ended by itself")
    except ref.Timeout:
        r.send(("nvim_input", "<C-c>"))
        print("endless macro, after <C-c>:", r.call("nvim_get_mode"))
    n.close()


def middle(i):
    """Read everything after a random key, then go on typing. Does the read change the end?"""
    c = gen.case(SEED, i); t = ref.tokens(c["keys"])
    if len(t) < 2: return None
    at = random.Random(i).randint(1, len(t) - 1); note = {}
    def ask(rpc):
        blocked = ref.type_keys(rpc, "".join(t[:at])); note["mode"] = rpc.call("nvim_get_mode")["mode"] + (" blocked" if blocked else "")
        if not blocked: rpc.lua(ref.READ); rpc.lua(ref.EXTRA)
        return ref.type_keys(rpc, "".join(t[at:]))
    a = ref.fresh(c["text"], False, ask)
    return note.get("mode"), bool(ref.diff(a, ref.rpc_case(c["text"], c["keys"]))), i, at


def walk(i):
    """The undo walk by script against the same walk with typed keys."""
    c = gen.case(SEED, i)
    n = ref.Embedded(c["text"]); n.rpc.call("nvim_command", ref.QUIET + ref.START, limit=60); ref.watch(n.rpc)
    try:
        if ref.type_keys(n.rpc, c["keys"]): ref.settle(n.rpc, "<Esc>")
        ref.settle(n.rpc, "<C-\\><C-n>"); out = []
        for name, key in (("u", "u"), ("r", "\x12")):
            while True:
                seq = n.rpc.call("nvim_eval", "undotree().seq_cur"); ref.settle(n.rpc, key)
                if n.rpc.call("nvim_eval", "undotree().seq_cur") == seq: break
                p = n.rpc.call("nvim_eval", "getcurpos()"); out.append([name, n.rpc.call("nvim_buf_get_lines", 0, 0, -1, True), *p[1:4]])
        got = ref.rpc_case(c["text"], c["keys"])
        return "timeout" if "timeout" in got else out != got["undo"]
    except ref.Timeout: return "timeout"
    finally: n.close()


def scroll(i):
    """Commands that depend on the window, on 100 lines, all keys at once against one by one against a terminal."""
    r = random.Random(i); t = ["line %d foo" % j for j in range(100)]
    k = "".join(r.choice(["<C-d>", "<C-u>", "<C-f>", "<C-b>", "H", "M", "L", "zt", "zz", "zb", "G", "gg", "40G", "5j", "9k", "<C-e>", "<C-y>", "ma", "`a"]) for _ in range(8))
    a = ref.rpc_case(t, k)
    return bool(ref.diff(a, ref.burst_case(t, k))), bool(ref.diff(a, ref.pty_case(t, k)))


if __name__ == "__main__":
    if len(sys.argv) < 2: barrier()  # any argument leaves this part out
    with ProcessPoolExecutor(2) as pool:
        got = [x for x in pool.map(middle, range(600), chunksize=20) if x]
        modes, bad = collections.Counter(x[0] for x in got), collections.Counter(x[0] for x in got if x[1])
        print("a read after a random key, by mode: cases", dict(modes)); print("  the end differs", dict(bad), [x[2:] for x in got if x[1]][:10])
        w = list(pool.map(walk, range(400), chunksize=20))
        print("undo walk by script against typed: %d cases, %d differ, %d timeouts" % (len(w), w.count(True), w.count("timeout")))
        s = list(pool.map(scroll, range(60)))
        print("window commands on 100 lines, 60 cases: all keys at once differs on %d, a terminal differs on %d" % (sum(x[0] for x in s), sum(x[1] for x in s)))
