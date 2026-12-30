"""The commands behind make test, parity and record. See PROTOCOL.md and adrs/checks.md."""
import argparse, collections, contextlib, glob, hashlib, io, json, multiprocessing, os, random, re, resource, subprocess, sys, time
import gen, nvim, patterns, stress, tui
from compare import Engine, compare, differ, digest, show
from nvim import HERE, ROOT, ask, esc, tokens, unesc

RECORDED = ROOT + "/recorded/"
SPIKE = os.path.dirname(gen.INDEX) + "/"
NOT_BUILT = [int(p) for p in open(HERE + "/not-built").read().split()]
JOBS = int(os.environ.get("JOBS", 2))  # the machine is shared
ENG = Engine()


# --- where cases come from ---
def sessions(phases):
    """Real editing sessions. Each step is a case of its own, typed from the start, since reading the state between keys can change it."""
    for f in sorted(os.listdir(HERE + "/sessions")):
        head, steps = open(HERE + "/sessions/" + f).read().rstrip("\n").split("\n\n", 1)
        head = dict(l.split(" ", 1) for l in head.split("\n"))
        if int(head["phase"]) not in phases: continue
        t = open(HERE + "/texts/" + f, newline="").read()
        steps = steps.split("\n")
        for i in range(len(steps)):
            yield {"id": "%s, step %d" % (f[:-4], i + 1), "phase": int(head["phase"]), "family": "session", "text": t, "keys": "".join(steps[:i + 1])}


def phase_of(text, keys, family):
    """The phase in which the engine knows every command of a case that a person wrote. Neovim's mode before each key tells what the key is."""
    ph = max(gen.PHASE.get(family, 2), 2)
    ed = nvim.KEPT; ed.text(text); prev, mode, waits = "", "n", False
    for k in tokens(keys):
        if waits and not prev.isdigit():  # a count waits too, but the key behind it is a command: d3iw
            if prev == "g" and k in "nN&'`*#" or prev in ("[", "]") and k in "'`": ph = 4
            if prev == "g" and k == "v": ph = max(ph, 3)
        elif mode in ("n", "no", "niI", "v", "V", "\x16"):
            if k in ("<C-o>", "<Tab>", "<C-i>", "<C-r>") and k != "<C-r>" or k in "mq@'`&*#nNQ/?:": ph = 4
            if mode == "no" and k in "ia" or mode in ("v", "V", "\x16") or k in ("v", "V", "<C-v>") and mode != "no": ph = max(ph, 3)
        ed.key(k); m = ed.call("nvim_get_mode"); prev, mode, waits = k, m["mode"], m["blocking"]
    return ph


def hard():
    for n, l in enumerate(open(SPIKE + "hard.tsv")):
        if l.startswith("#") or not l.strip(): continue
        family, text, keys, tag, what = l.rstrip("\n").split("\t")
        yield {"id": "hard.tsv %d, %s" % (n + 1, what), "family": family, "text": text.replace("\\n", "\n").replace("\\t", "\t") + "\n", "keys": keys}


def found():
    """What fresh cases found, in its shortest form. Neovim gives the answer."""
    for n, l in enumerate(open(HERE + "/found.tsv")):
        if l.startswith("#"): continue
        text, keys = l.rstrip("\n").split("\t")
        yield {"id": "found.tsv %d" % (n + 1), "phase": 6, "family": "found", "text": unesc(text), "keys": keys}


def generated():
    """The sample of the first generator, three cases for each row. It asks for the same texts and keys again."""
    for c in recorded("generated"): yield {k: c[k] for k in ("id", "phase", "family", "text", "keys")}


def made():
    """A sample that never changes: two cases for each row."""
    rows = gen.rows()
    for i in range(2 * len(rows)):
        c = gen.case("recorded", i, rows[i % len(rows)], 4)
        yield {"id": "made %d, %s %s" % (i, *c["row"][:2]), "phase": c["row"][3], "family": c["row"][2], "text": c["text"], "keys": gen.plain(c["before"] + c["focus"] + c["after"])}


def pattern_cases():
    """Patterns that a person types and a random sample that never changes. They need no command of phase 4 but the search itself."""
    for c in [*patterns.real(), *(patterns.case("recorded", i) for i in range(300))]: yield {**c, "phase": 0}


# --- recordings ---
def squeeze(states):
    """Only what changes from one state to the next, and a digest in place of a long value."""
    out, last = [], {}
    for s in states:
        s = {k: digest(v) if len(v) > 300 else v for k, v in sorted(s.items())}  # in order, so that recording again shows what changed
        out.append({**{k: v for k, v in s.items() if last.get(k) != v}, **{k: None for k in last if k not in s}})
        last = s
    return out


def expand(states):
    out, last = [], {}
    for s in states:
        last = {k: v for k, v in {**last, **s}.items() if v is not None}
        out.append(last)
    return out


def record(o):
    ask("", "")
    for name, items in (("sessions", sessions([2, 3, 4])), ("hard", hard()), ("found", found()), ("generated", list(generated())), ("made", made()), ("patterns", pattern_cases())):
        if o.only not in (None, name): continue
        lines, text = [], None
        for c in items:
            if "phase" not in c: c["phase"] = phase_of(c["text"], c["keys"], c["family"])
            ref = ask(c["text"], c["keys"])
            if "runaway" in ref: print("left out, it does not end: %s %s" % (c["id"], c["keys"])); continue
            c["walk"], c["states"] = ref["walk"], squeeze(ref["states"])
            t = c.pop("text")
            if t != text: c["text"] = text = t  # else the text of the line before
            lines.append(json.dumps(c, ensure_ascii=False))
        os.makedirs(RECORDED, exist_ok=True)
        with open(RECORDED + name + ".jsonl", "w") as f: f.write("\n".join(lines) + "\n")
        print("recorded/%s.jsonl: %d answers of Neovim" % (name, len(lines)))
    if o.only: return
    # The phase of each case from the help needs Neovim once as well, so it is a column of the file.
    lines = open(HERE + "/help.tsv").read().splitlines()
    for i, l in enumerate(lines):
        if l.startswith("#"): continue
        f = l.split("\t"); f[0] = str(phase_of(unesc(f[2]), f[3], "")); lines[i] = "\t".join(f)
        miss = unlike_help(ask(unesc(f[2]), f[3])["states"][0], f[4:])
        if miss: sys.exit("Neovim breaks its help: %s: %s" % (l, miss))
    open(HERE + "/help.tsv", "w").write("\n".join(lines) + "\n")
    print("check/help.tsv: Neovim gives all %d answers of its help" % sum(not l.startswith("#") for l in lines))


def recorded(name):
    text = None
    for l in open(RECORDED + name + ".jsonl"):
        c = json.loads(l); text = c["text"] = c.get("text", text); c["states"] = expand(c["states"]); yield c


# --- make test ---
def unlike_help(state, want):
    return "; ".join("%s is %s, the help says %s" % (k, state.get(k, "nothing"), v) for k, v in zip(want[::2], want[1::2]) if state.get(k, "nothing") != v)


def from_help():
    """Cases whose answer was worked out from Neovim's help, and Neovim gives the same."""
    for l in open(HERE + "/help.tsv"):
        if l.startswith("#"): continue
        phase, tag, text, keys, *want = l.rstrip("\n").split("\t")
        miss = unlike_help(ENG.ask(unesc(text), keys, [0, 0])[0], want)
        yield int(phase), "help tag %s: text %s keys %s: %s" % (tag, text, keys, miss) if miss else None


def not_built():
    """What is not built still takes the keys that belong to it: the next x is then as if nothing had been typed."""
    def after(text, keys): return ENG.ask(text, keys, [0, 0])[0]
    rules = []
    lines = "ab (cd) x\nef 'gh' <b>ij</b>, k\n\nkl x\n"
    def left(ks): return [k for k in ks if [after(lines, "majw" + k + "x").get(n) for n in ("text", "cursor", "mode", "pending")] != alone]
    alone = [after(lines, "majwx").get(n) for n in ("text", "cursor", "mode", "pending")]
    motions = """h j k l 0 ^ $ _ | w W b B e E ge gE gg G gj gk g_ gn { } ( ) % + - ; , n N * # fk Fe t, Te `a 'a [[ ]] [( ]) <CR> <Down> <BS> /k<CR> ?a<CR>
        3j 2w vj Vw <C-v>j <Esc>""".split() + [a + o for a in "ia" for o in ["w", "W", "s", "p", "b", "B", "t", "(", ")", "[", "]", "{", "}", "<lt>", ">", '"', "'", "`"]]
    for o, twice in (("=", ["="]), ("gq", ["q", "gq"]), ("gw", ["w", "gw"]), ("zf", [])):
        bad = left([c + o + m for c in ("", "2") for m in motions + twice])
        rules += [("%s takes its motion and does nothing%s" % (o, ", but not in " + " ".join(bad) if bad else ""), not bad)]
        ends = [after(lines, "majw" + v + "jl" + o) for v in ("v", "V", "<C-v>")]
        rules += [("%s on a selection ends it and changes nothing" % o, all(s.get("text") == esc(lines) and s.get("mode") == "n" for s in ends))]
    bad = left(["<C-w>" + k for k in "s v n w W p t b h j k l H J K L T r R x c o q z d i f ] + - = _ | 5+ 10_ gf gt g] <C-w> <C-s> <Down> <Esc>".split()])
    rules += [("CTRL-W takes its key and does nothing%s" % (", but not in " + " ".join(bad) if bad else ""), not bad)]
    return rules


def our_rules(quick_run=False):
    """What only PROTOCOL.md promises."""
    def wire(*lines): return subprocess.run(ENG.argv, input="\n".join(lines) + "\n", capture_output=True, text=True).stdout
    odd = "a\\\\b\\x01\\x7f é日\\n"
    rules = [("a text comes back as it went in", "text " + odd + "\n" in wire("text " + odd, "state")),
             ("an empty text and one empty line are not the same", "text \n" in wire("text ", "state") and "text \\n\n" in wire("text \\n", "state")),
             ("a new text leaves nothing from the one before", "text b\n" in wire("text a", "key x", "text b", "state")),
             ("an indent of 0 columns counts as 1", "text  a\n" in wire("text a", "indent 0 1", "key >", "key >", "state")),
             ("a match over a line end has an entry for each line", "matches 1 1 2,2 0 1\n" in wire("text ab\\ncd\\n", "matches 1 9 b\\\\nc", "state")),
             ("matches without a pattern and without a search are none", "matches \n" in wire("text ab", "matches 1 9", "state")),
             ("matches change nothing", "text ab\n" in wire("text ab", "matches 1 9 b", "state") and "reg /" not in wire("text ab", "matches 1 9 b", "state")),
             ("matches want two lines", wire("matches x").startswith("error ")),
             ("a cursor outside the text goes to the nearest place", "cursor 2 1\n" in wire("text ab\\ncd\\n", "cursor 9 9", "state") and "cursor 1 0\n" in wire("text ab\\ncd\\n", "key j", "cursor 0 0", "state")),
             ("a cursor inside a character goes to its start", "cursor 1 1\n" in wire("text aé\\n", "cursor 1 2", "state")),
             ("a cursor wants two numbers", wire("cursor 1").startswith("error ")),
             ("the two registers of the clipboard are one", "reg + v b\n" in wire("text ab", "register * b", "state") and "reg *" not in wire("text ab", "register * b", "state")),
             ("a register set from outside is not what \"\" means", 'reg "' not in wire("text ab", "register + b", "state")),
             ("a register wants a name and a text", wire("register").startswith("error ")),
             ("an indent wants two numbers", wire("indent x").startswith("error ")),
             ("a state ends with a line end", wire("state").endswith("\nend\n")),
             ("an unknown line, key and escape are errors", [l[:6] for l in wire("foo", "key <Foo>", "text \\q").split("\n")] == ["error "] * 3 + [""]),
             ("every key of the protocol is known", "error" not in wire(*["key " + k for k in re.findall("<[A-Z][^>]*>", open(HERE + "/PROTOCOL.md").read()) if k != "<C-x>"], "key <lt>", "key  ", "key é"))]
    def after(text, keys): return ENG.ask(text, keys, [0, 0])[0]
    def refused(text, keys): s = after(text, keys); return s.get("text") == esc(text) and "message" in s and s.get("mode") == "n"
    out = [r"a\@<=b", r"a\@<!b", r"a\@>b", r"a\&ab", r"a\%[b]", r"\%^a", r"a\%$", r"\%Va", r"\%#a", r"\%1la", r"\%1ca", r"\%1va", r"\%'aa", r"\%d97", r"\%x61", r"\%o141", r"\%u0061", r"\Za", "[[=a=]]", "[[.a.]]",
           r"\i", r"\I", r"\f", r"\F", r"\p", r"\P", r"\ba", r"\_i", r"\va@<=b", r"\v%^a"]
    for p in out:
        rules += [("the pattern item in %s is out, so /%s is an error and moves nothing" % (p, p), refused("xab ab\n", "/" + patterns.keys(p) + "<CR>") and after("xab ab\n", "/" + patterns.keys(p) + "<CR>").get("cursor") == "1 0"),
                  ("the pattern item in %s is out, so :s is an error and changes nothing" % p, refused("xab ab\n", ":s/" + patterns.keys(p) + "/X/<CR>"))]
    rules += [("%s is an error and changes nothing" % k, refused("ab\nab\nab\n", patterns.keys(k) + "<CR>")) for k in (r":s/a/\=1/", ":s/a/b/c", ":3,1s/a/b/", ":3,1d", ":g/a/w", ":g/a/normal x", ":g/a/g/b/d", ":3,1g/a/d", ":g a d", ":s/a/b/x", ":9s/a/b/", r":s/\(a/b/")]
    host = after("ab\nab\n", ":w<CR>")
    def long_line(then):
        """It stops in the middle, so there are both kinds of word, and what it has not reached is still there."""
        s = after("ab" * 20000 + "\n", ":s/a/xx/g<CR>" + then); text = s.get("text", "")
        return text == "ab" * 20000 + "\\n" if then else "message" in s and "xxb" in text and text.replace("xx", "a") == "ab" * 20000 + "\\n"
    # The macro is typed while it records, so its text stands in the first line once already.
    four, says = "a\nb\nc\nd\n", "qaA!<Esc>:w<CR>:q<CR>A?<Esc>q$x"
    rules += [("a line for the host is handed over", host.get("host") == "w" and "message" not in host),
              ("a line for the host keeps its range", after("ab\n", ":1,$w out<CR>").get("host") == "1,$w out"),
              ("a line for the host does not stop what follows", after("ab\n", ":w<CR>x").get("text") == "b\\n"),
              ("the host sees a line once", "host" not in after("ab\n", ":w<CR>x")),
              ("a macro hands over each of its lines", after(four, says + "@a").get("host") == "w\nq"),
              ("so does a count of a macro", after(four, says + "2@a").get("host") == "w\nq\nw\nq"),
              ("so does a macro on selected lines", after(four, says + "Vj@a").get("host") == "w\nq\nw\nq"),
              ("so does a macro on selected lines inside another", after(four, says + "qbVj@aqGk@b").get("host") == "w\nq\nw\nq"),
              ("what stands behind a line for the host is played", after(four, says + "jVj@a").get("text") == "a!\\nb!?\\nc!?\\nd\\n"),
              ("a macro that calls itself around a line for the host ends", "message" in after("ab\n", "qaq" + "qaA!<Esc>:w<CR>@aq@a")),
              *[("all that %s with lines for the host does is one step of undo" % k, ENG.ask(four, says + "j" + k, [1, 1])[2].get("text") == "a!\\nb\\nc\\nd\\n") for k in ("@a", "2@a", "Vj@a")],
              ("the last 1000 steps can be undone", "text %s\n" % ("a" * 1100) in wire("text " + "a" * 1200, *["key x"] * 1100, *["key " + k for k in "2000u"], "state")),
              ("a substitute that takes too long loses nothing of the line, and u takes it back", long_line("") and long_line("u")),
              ("a slow pattern ends in time", "broken" not in after("a" * 40 + "\n", r"/\(a*\)*b<CR>") and refused("a" * 40 + "\n", r"/\(a*\)*b<CR>"))]
    # Processor time, since the machine is shared. Each takes a tenth of this. One line after the other took from 2 to 10 seconds.
    many = 80000
    def quick(keys, text):
        was = resource.getrusage(resource.RUSAGE_CHILDREN)
        out = wire("text " + "a line\\n" * many, *("key " + k for k in tokens(keys)), "state")
        now = resource.getrusage(resource.RUSAGE_CHILDREN)
        return "text %s\n" % text in out and "message" not in out and now.ru_utime + now.ru_stime - was.ru_utime - was.ru_stime < 1
    rules += [("%s on %d lines takes less than a second" % (k, many), quick(k, t)) for k, t in
              ((":g/a/<CR>", "a line\\n" * many), (":g/a/d<CR>", ""), (":g/a/d<CR>u", "a line\\n" * many), (":g/a/d<CR>u<C-r>", ""), (":g/a/s/a/b/<CR>", "b line\\n" * many))]
    rules += not_built()
    rules = [(0, None if ok else "our rule: " + what) for what, ok in rules]
    if quick_run: return rules
    known, (seed, count, bad) = stress.known(), stress.fresh(60, 40)
    print("stress: %d fresh cases, seed %s" % (count, seed))
    return rules + [(0, m) for m in known + bad + [None] * (count - len(bad)) + ([] if count else ["stress: no fresh case was played"])]


def test(o):
    """The replayed checks. What they print has to be plain, so it is looked at here, where nothing has to run twice for it."""
    out = io.StringIO()
    try:
        with contextlib.redirect_stdout(out): code = replayed(o.quick)
    finally: print(out.getvalue(), end="")
    odd = [l for l in out.getvalue().split("\n") if "\x1b" in l]
    if odd: print("FAILS  an escape code in this output: %r" % odd[0])
    return code or bool(odd)


def replayed(quick_run):
    results = [("Neovim, recorded: " + n, [(c["phase"], (lambda d: d and "%s: text %s keys %s: %s" % (c["id"], esc(c["text"][:200]), c["keys"], show(d)))(
        compare(c, ENG.ask(c["text"], c["keys"], c["walk"])))) for c in recorded(n)]) for n in ("sessions", "hard", "found", "generated", "made", "patterns")]
    results += [("the published help", list(from_help())), ("our own rule", our_rules(quick_run)), *([] if quick_run else tui.results())]
    bad = [m for _, rs in results for ph, m in rs if m and ph not in NOT_BUILT]
    bad += ["no check left in: " + name for name, rs in results if not rs and ("terminal" not in name or not os.environ.get("ONLY"))]  # ONLY can leave out the terminal's
    # An accepted difference still counts as a miss below and is named on every run. It only does not stop the run.
    known = [i for f in sorted(glob.glob(ROOT + "/exceptions/*.md")) for i in re.findall(r"^- \*\*Recorded:\*\* (.*)$", open(f).read(), re.M)]
    still = [i for i in known if any(m.startswith(i + ":") for m in bad)]
    bad = [m for m in bad if not any(m.startswith(i + ":") for i in still)] + ["%s passes now, so take it out of exceptions/" % i for i in known if i not in still]
    if still: print("ACCEPTED, STILL A MISS: " + "; ".join(still))
    for m in bad[:50]: print("FAILS  " + m)
    if len(bad) > 50: print("and %d more" % (len(bad) - 50))
    print("%-30s %7s %7s %10s" % ("source of the answer", "checks", "pass", "not built"))
    print("%-30s %7d %7s %10s   make parity asks it" % ("Neovim, live", 0, "-", "-"))
    for name, rs in results:
        on = [m for ph, m in rs if ph not in NOT_BUILT]
        print("%-30s %7d %7d %10d" % (name, len(on), on.count(None), len(rs) - len(on)))
    if NOT_BUILT: print("NOT BUILT: phase %s. Their checks do not count above. The list is check/not-built." % ", ".join(map(str, NOT_BUILT)))
    return bool(bad)


# --- make parity ---
def judge(c):
    """One generated case, asked live."""
    before, focus, after = (gen.plain(gen.balance(c[k])) for k in ("before", "focus", "after"))
    keys = before + focus + after
    ref = ask(c["text"], keys)
    if "runaway" in ref: return "runaway", "message" in ENG.ask(c["text"], keys, [0, 0])[0], None
    diff = compare(ref, ENG.ask(c["text"], keys, ref["walk"]))
    # The command does something if the case ends in another way without it.
    without = ask(c["text"], before + after)
    does = "runaway" in without or without["walk"] != ref["walk"] or any(set(differ(a, b)) - {"message"} for a, b in zip(ref["states"], without["states"]))
    return "does" if does else "nothing", diff is None, diff and diff[1]


def one_case(a):
    """The case and, as long as Neovim says that the command does nothing in it, others of the same row, TRIES in all. All of them are compared."""
    seed, i, row, phase = a; out = []
    for n in range(TRIES):
        b = (seed, "%d.%d" % (i, n), row, phase); out.append((b, judge(gen.case(*b))))
        if out[-1][1][0] != "nothing": break
    return out


def one_shrink(a):
    a, names = a
    c = gen.case(*a)
    def bad(text, keys):
        ref = ask(text, keys)
        if "runaway" in ref: return None
        d = compare(ref, ENG.ask(text, keys, ref["walk"]))
        return d if d and d[1] == names else None  # the same kind of difference, or the shortest form is of another one
    text, keys = gen.shrink(c["text"], gen.balance(c["before"] + c["focus"] + c["after"]), bad)
    d = bad(text, keys)
    return a[2], text, keys, show(d) if d else "steady only in the long form"


def one_step(c):
    ref = ask(c["text"], c["keys"])
    d = compare(ref, ENG.ask(c["text"], c["keys"], ref["walk"]))
    return c["id"], d and show(d)


def one_pattern(a):
    c = patterns.case(*a)
    ref = ask(c["text"], c["keys"])
    if "runaway" in ref: return a[1], c, False, "Neovim does not end"
    d = compare(ref, ENG.ask(c["text"], c["keys"], ref["walk"]))
    return a[1], c, "message" not in ref["states"][0], d and show(d)


def fresh_patterns(o):
    seed = o.seed or "%08x" % random.SystemRandom().getrandbits(32)
    with multiprocessing.Pool(JOBS) as pool: res = pool.map(one_pattern, [(seed, i) for i in range(o.count)], 8)
    bad = [x for x in res if x[3]]
    for i, c, _, d in bad[:o.shrink]: print("  %d\ttext %s\tkeys %s\t%s" % (i, esc(c["text"]), c["keys"], d))
    hit = [x for x in res if x[2]]
    print("seed %s: %s of the patterns that match, %d of %d. Without a match %d of %d." % (seed, pct(sum(not x[3] for x in hit), len(hit)).strip(), sum(not x[3] for x in hit), len(hit), sum(not x[3] for x in res if not x[2]), len(res) - len(hit)))


def pct(a, b): return "%6.2f%%" % (100 * a / b) if b else "      -"


FULL = 20  # cases of a row that did something, before its number says much
TRIES = 6
CHUNK = 540  # seconds after which a long run stops, to go on when the same command is given again


def lap(seed, n, rows, res):
    """The next cases, from the kind of those before: each row until FULL of its cases did something in Neovim, then any row."""
    r, did = random.Random("%s/lap/%d" % (seed, n)), collections.Counter(row for tries in res for (_, _, row, _), (kind, _, _) in tries if kind == "does")
    short = [[row for row in rows if did[row] < i] for i in range(FULL, 0, -1)]
    if not short[0]: return [r.choice([x for x in rows if x[2] == f]) for f in r.choices(sorted({x[2] for x in rows}), k=100)]
    return [row for part in reversed(short) for row in r.sample(part, len(part))]


def answers(pool, seed, rows, phase, count):
    """The judged cases, or None if the time is up. What is done is kept in a file that belongs to this engine and this generator."""
    todo, res, start = [], [], time.time()
    what = hashlib.sha256(b"".join(open(f, "rb").read() for f in (ENG.argv[0], gen.__file__, nvim.__file__)) + repr((seed, rows, phase)).encode()).hexdigest()[:16]
    os.makedirs(ROOT + "/tmp/parity", exist_ok=True)
    with open("%s/tmp/parity/%s-%s" % (ROOT, seed, what), "a+") as f:
        f.seek(0); res = [[((a[0], a[1], tuple(a[2]), a[3]), x) for a, x in tries] for tries in map(json.loads, f)]
        while len(todo) < count:
            todo += [(seed, len(todo) + i, row, phase) for i, row in enumerate(lap(seed, len(todo), rows, res[:len(todo)]))]
            for tries in pool.imap(one_case, todo[len(res):count], 4):
                res.append(tries); f.write(json.dumps(tries) + "\n")
                if time.time() > start + CHUNK: return print("%d of %d cases are done. Give the same command again to go on." % (len(res), count))
    return [(a[2], a, x) for tries in res[:count] for a, x in tries]


def parity(o):
    phase = o.phase or (NOT_BUILT[0] if NOT_BUILT else 4)
    fams = o.family.split(",") if o.family else [f for f, p in gen.PHASE.items() if p <= phase]
    if set(fams) - set(gen.PHASE): sys.exit("no such family. There are: " + " ".join(gen.PHASE))
    seed = o.seed or "%08x" % random.SystemRandom().getrandbits(32)
    by = {f: [r for r in gen.rows() if r[2] == f and (o.family or r[3] <= phase) and (not o.row or r[1] == o.row)] for f in fams}
    by = {f: rs for f, rs in by.items() if rs}
    if not by: sys.exit("no row fits")
    print("seed %s. The same cases again: make parity SEED=%s COUNT=%d PHASE=%d%s%s" % (seed, seed, o.count, phase, " FAMILY=" + o.family if o.family else "", " ROW='%s'" % o.row if o.row else ""), flush=True)
    fams = list(by); start = time.time()
    with multiprocessing.Pool(JOBS) as pool:
        res = answers(pool, seed, [r for rs in by.values() for r in rs], phase, o.count)
        if not res: return 3
        if not o.family and not o.row:
            steps = pool.map(one_step, sessions(range(2, phase + 1)), 1)
            print("\nReal sessions, step by step: %d of %d steps agree" % (sum(not d for _, d in steps), len(steps)))
            seen = set()
            for i, d in steps:
                if d and i.split(",")[0] not in seen: seen.add(i.split(",")[0]); print("  first difference in %s: %s" % (i, d))
        did = collections.Counter(row for row, _, (kind, _, _) in res if kind == "does")
        rows, fam, quiet, run, bad = (collections.defaultdict(lambda: [0, 0]) for _ in range(5))
        failed, endless = collections.defaultdict(list), []
        for row, a, (kind, ok, names) in res:
            if kind == "runaway": run[0][0] += ok; run[0][1] += 1; endless.append(a); continue
            if kind == "nothing": quiet[row[2]][0] += ok; quiet[row[2]][1] += 1
            if kind == "does" or not ok:
                for d, k in ((rows, row), (fam, row[2])): d[k][0] += ok; d[k][1] += 1
            if not ok: failed[row].append((a, names))
        print("\nAgreement by row, the worst first")
        for row, (a, b) in sorted(rows.items(), key=lambda x: (x[1][0] / x[1][1], x[0])):
            if a < b: print("  %s %4d of %-4d %-17s %-13s %s" % (pct(a, b), a, b, row[0], row[2], row[1]))
        print("  and %d rows without a difference" % sum(a == b for a, b in rows.values()))
        few = sorted((did[r], r) for rs in by.values() for r in rs if did[r] < FULL)
        print("\nRows with fewer than %d cases that did something: %d of %d%s" % (FULL, len(few), sum(map(len, by.values())), "".join("\n  %4d %-17s %-13s %s" % (n, r[0], r[2], r[1]) for n, r in few[:30])))
        pick = [x for n in range(o.shrink) for fs in failed.values() for x in fs[n:n + 1]][:o.shrink]
        found = {}
        for row, text, keys, d in pool.imap_unordered(one_shrink, pick): found.setdefault((text, keys), (row, d))
        print("\nThe shortest form of %d of %d differences, %d distinct. One case again: python3 check/check.py one TEXT KEYS" % (len(pick), sum(map(len, failed.values())), len(found)))
        for (text, keys), (row, d) in sorted(found.items(), key=lambda x: (x[1][0][2], len(x[0][1]))): print("  %s\ttext %s\tkeys %s\t%s" % (row[2], esc(text), keys, d))
        pool.close(); pool.join()
    print("\nAgreement by family")
    none = [f for f in fams if f not in fam]  # a small COUNT does not reach every family
    if none: print("  no case: " + ", ".join(none))
    fams = [f for f in fams if f in fam]
    for f in fams: print("  %s %5d of %-5d %s" % (pct(*fam[f]), *fam[f], f))
    a, b = (sum(x[i] for x in fam.values()) for i in (0, 1))
    qa, qb = (sum(x[i] for x in quiet.values()) for i in (0, 1))
    print("\nCommands that do nothing in Neovim, such as fx without an x: %d of %d agree. The others are in the numbers above too." % (qa, qb))
    print("Cases that never end: %d. They count nowhere. The engine reported %d of them." % (run[0][1], run[0][0]))
    for e in endless: x = gen.case(*e); print("  text %s\tkeys %s" % (esc(x["text"]), gen.plain(x["before"] + x["focus"] + x["after"])))
    # A family with many rows has many cases, so the number over all says little about a small one such as macros.
    print("Each family counted alike: %s" % pct(sum(x / y for x, y in fam.values()), len(fam)).strip())
    print("OVERALL %s, %d of %d cases, %d s" % (pct(a, b).strip(), a, b, time.time() - start))
    if NOT_BUILT: print("NOT BUILT: phase %s" % ", ".join(map(str, NOT_BUILT)))


def one(o):
    ref = ask(unesc(o.text), o.keys)
    if "runaway" in ref: print("Neovim does not end")
    got = ENG.ask(unesc(o.text), o.keys, ref.get("walk", [0, 0]))
    for name, s in (("Neovim", ref.get("states", [{}])[0]), ("engine", got[0])):
        print(name); print("".join("  %s %s\n" % x for x in sorted(s.items())), end="")
    if "states" in ref: d = compare(ref, got); print(show(d) if d else "They agree, undo and redo too.")


if __name__ == "__main__":
    p = argparse.ArgumentParser(); s = p.add_subparsers(dest="do", required=True)
    q = s.add_parser("test"); q.add_argument("--quick", action="store_true", help="without the random stress and without the terminal program")
    q = s.add_parser("record"); q.add_argument("only", nargs="?", help="one file of recorded/, without its ending")
    q = s.add_parser("one"); q.add_argument("text"); q.add_argument("keys")
    q = s.add_parser("parity")
    q.add_argument("--count", type=int, default=800); q.add_argument("--family"); q.add_argument("--row"); q.add_argument("--seed")
    q.add_argument("--phase", type=int, help="the surrounding commands come from phases up to this one"); q.add_argument("--shrink", type=int, default=40, help="how many differences to shorten")
    q = s.add_parser("patterns"); q.add_argument("--count", type=int, default=800); q.add_argument("--seed"); q.add_argument("--shrink", type=int, default=40, help="how many differences to print")
    o = p.parse_args()
    try: code = {**globals(), "patterns": fresh_patterns}[o.do](o)
    finally: nvim.close(); ENG.close()
    sys.exit(code or 0)
