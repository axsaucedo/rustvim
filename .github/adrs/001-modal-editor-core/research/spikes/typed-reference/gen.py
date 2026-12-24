"""Random cases. case(seed, i) is always the same case. Keys are in nvim_input notation, a literal < is <lt>."""
import random
from ref import tokens

WORDS = ["foo", "bar", "baz", "a", "I", "one", "two_2", "x-y", "(foo)", "(a (b) c)", "[bar]", "[]", "{ a b }", "{x}", '"quo te"', "'s'", "f(a, b)",
         "<b>bold</b>", "<i></i>", "end.", "Is it?", "Yes!", "a,b;c", "7", "-3", "099", "0x1f", "é", "ñandú", "日本", "🙂", "e" + chr(0x301), "===", "foo.bar"]
SEPS = [" "] * 8 + ["  ", "\t", ", "]
PATS = ["foo", "o", "a", "[aeiou]", r"\<lt>b", r"o\>", "^", "$", r"\s\+", r"\(o\)\1", r"b.", r"a\|e", r"\vo+", r"o\zs.", "é", "zzz", r"\d\+", ".*", r"\cFOO", r"\w\+\ze "]
REPS = ["", "X", "&&", r"\0-", r"\u&", r"[\1]", "~", r"a\rb", "é"]
CH = list("aeobfr(),.\" ") + ["é", "<lt>", ">"]
MOVES = "h j k l 0 ^ $ w b e ge W B E gE { } ( ) % G gg + - _ | g_ go <CR> <BS> <Space>".split()
OBJ = [a + b for a in "ia" for b in ["w", "W", "s", "p", "(", ")", "b", "[", "{", "B", "<lt>", "t", '"', "'", "`"]]
REGS = list("abcd")


def text(r):
    out = []
    for _ in range(r.randint(1, 9)):
        k = r.random()
        if k < 0.15: out.append("")
        elif k < 0.2: out.append(r.choice([" ", "\t", "   "]))
        else:
            l = r.choice(["", "", "", "  ", "\t", " \t"]) + "".join(r.choice(WORDS) + r.choice(SEPS) for _ in range(r.randint(1, 7)))
            out.append(l if r.random() < 0.25 else l.rstrip())
    return out


def cnt(r): return r.choice(["", "", "", "", "", "2", "3", "5", "12"])
def reg(r): return r.choice(["", "", "", '"' + r.choice(REGS), '"' + r.choice("AB"), '"_', '"1', '"-'])
def find(r): return r.choice("fFtT") + r.choice(CH)
def look(r): return r.choice("//?") + r.choice(PATS) + "<CR>"
def mark(r): return r.choice("'`") + r.choice(REGS + REGS + ["[", "]", "<lt>", ">", "^", ".", "'"])


def look_off(r):
    c = r.choice("/?")
    return c + r.choice(PATS) + c + r.choice(["e", "s+1", "b-1", "+1", "-1", "e-1", ";/o"]) + "<CR>"


def typed(r, n=4):
    s = ""
    for _ in range(r.randint(1, n)):
        s += r.choice(["ab", "x", "foo ", " ", "é", "日", "(", ". ", "1", "a b c", "ab", "x", "<CR>", "<Tab>", "<BS>", "<C-w>", "<C-u>", "<C-h>", "<C-t>", "<C-d>",
                       "<C-r>" + r.choice(REGS + ['"', "0", "-", "."]), "<C-r><C-o>" + r.choice(REGS), "<C-a>", "<C-v>065", "<C-v><Tab>", "<C-v>u00e9", "<C-y>", "<C-e>",
                       "<C-k>a:", "<C-o>" + r.choice(["x", "dw", "0", "p", "D", "2l", "u"]), "<Left>", "<Right>", "<Up>", "<Down>", "<Home>", "<End>", "<Del>", "<C-g>u"])
    return s


def motion(r):
    k = r.random()
    if k < 0.6: return cnt(r) + r.choice(MOVES)
    return find(r) if k < 0.8 else r.choice(";,nN") if k < 0.88 else look(r) if k < 0.94 else mark(r)


def target(r): return r.choice(["", "", "", "", "", "v", "V", "<C-v>"]) + motion(r) if r.random() < 0.6 else cnt(r) + r.choice(OBJ)


def dyc(r, t=None):
    o = r.choice("dydc")
    return reg(r) + cnt(r) + o + (t or o) + (typed(r) + "<Esc>" if o == "c" else "")


def operator(r):
    k = r.random()
    if k < 0.45: return dyc(r, target(r))
    if k < 0.6: return dyc(r)
    if k < 0.8: return cnt(r) + r.choice([">", "<lt>", "g~", "gu", "gU", "=", "gq", "gw", "g?"]) + target(r)
    if k < 0.87: return cnt(r) + r.choice([">>", "<lt><lt>", "g~~", "guu", "gUU", "==", "gqq", "g??"])
    return reg(r) + cnt(r) + r.choice(["x", "X", "D", "Y", "J", "gJ", "~", "r" + r.choice(["x", "é", "<CR>", "<Tab>"]), "<C-a>", "<C-x>"])


def textobject(r):
    o = r.choice(["d", "y", "c", "gU", ">", "v"])
    s = o + cnt(r) + r.choice(OBJ)
    if o == "c": return s + typed(r) + "<Esc>"
    return s + (r.choice(["d", "y", "<Esc>", r.choice(OBJ) + "d"]) if o == "v" else "")


def insert(r): return cnt(r) + r.choice(["i", "a", "I", "A", "o", "O", "gi", "gI", "s", "S", "C", "R", "gR"]) + typed(r, 6) + "<Esc>"


VOP = ["d", "y", "x", "X", "D", "Y", "J", "gJ", "~", "u", "U", ">", "<lt>", "=", "p", "P", "rz", "r<CR>", "<Esc>", "<C-a>", "g<C-a>", "<C-x>", "gq", "g?", ":s/o/0/<CR>", "*", "#"]


def area(r, start):
    more = ["j", "$", "2j", "l"] if start == "<C-v>" else [cnt(r) + r.choice(OBJ)]
    return start + "".join(r.choice([motion(r), motion(r), motion(r), "o", "O"] + more) for _ in range(r.randint(1, 3)))


def on_area(r):
    if r.random() < 0.2: return r.choice("csCSR") + typed(r) + "<Esc>"
    return reg(r) + cnt(r) + r.choice(VOP)


def visual(r): return (area(r, r.choice("vVv")) if r.random() < 0.85 else r.choice(["gv", "3v", "1v"])) + on_area(r)


def block(r):
    do = r.choice(["I", "A", "$A", "c"]) + typed(r, 3) + "<Esc>" if r.random() < 0.5 else on_area(r)
    return area(r, "<C-v>") + do + r.choice(["", "", cnt(r) + r.choice("pP")])


def put(r):
    a = r.choice(["yy", "yw", "dd", "diw", "2yy", "y$", "<C-v>jly", "<C-v>jd", "vey", "x"])
    return (r.choice(["", '"' + r.choice(REGS), '"' + r.choice("AB")]) + a + r.choice(["", motion(r)])
            + r.choice(["", "", '"' + r.choice(REGS + list('0123-."/:'))]) + cnt(r) + r.choice(["p", "P", "gp", "gP", "]p", "[p"]))


def undo(r): return r.choice(["u", "u", "u", "2u", "3u", "<C-r>", "2<C-r>", "U", "g-", "g+", "2g-", ":undo 1<CR>", ":undo 0<CR>", ":redo<CR>"])


def search(r):
    return r.choice([look(r), look(r), look_off(r), cnt(r) + look(r), "n", "N", "2n", "*", "#", "g*", "g#", "//<CR>", "??<CR>", "//e<CR>",
                     "d" + look(r), "d" + look_off(r), "dgn", "gNd", "cgnX<Esc>", "yn", "dN"])


def substitute(r):
    if r.random() < 0.25: return r.choice(["&", "g&", ":&&<CR>", ":%&&<CR>", ":~<CR>", ":s<CR>", ":s 3<CR>"])
    s = ":" + r.choice(["", "", "%", "%", "1,3", ".,+2", "'<lt>,'>", ".,$", "2", "/a/,$"]) + "s"
    sep = r.choice("//#")
    s += sep + r.choice(PATS + [""] * 3) + sep + r.choice(REPS) + sep
    if r.random() < 0.1: return s + "gc<CR>" + r.choice(["yyn", "ya", "nq", "l", "y<Esc>"])
    return s + r.choice(["", "g", "g", "i", "ge", "n", "&", "I"]) + "<CR>"


def macro(r):
    q = r.choice(REGS[:3])
    if r.random() < 0.25: return cnt(r) + "@" + r.choice([q, q, "@", '"', "1"])
    body = "".join(any_of(r, ["motion", "find", "operator", "insert", "dot", "search", "put", "visual"])[1] for _ in range(r.randint(1, 3)))
    return "q" + r.choice([q, q, q, q.upper()]) + body + "q" + r.choice(["", motion(r)]) + r.choice(["", cnt(r) + "@" + q, cnt(r) + "@" + q, "@" + q + "@@"])


def marks(r):
    m = r.choice(REGS)
    return r.choice(["m" + m + motion(r) + r.choice(["", "d", "y", "g~"]) + r.choice("'`") + m, "m" + m, mark(r), "d" + mark(r), "y" + mark(r), "``", "''",
                     "m[", "m]", "m<lt>", "m>", "g;", "g,", "<C-o>", "<Tab>", ":delmarks " + m + "<CR>", ":k" + m + "<CR>", ":'" + m + "<CR>", ":2ma " + m + "<CR>", "G<C-o>"])


FAMILIES = {"motion": motion, "find": lambda r: cnt(r) + find(r) + r.choice(["", ";", ",", "2;"]), "operator": operator, "textobject": textobject, "insert": insert,
            "visual": visual, "block": block, "put": put, "undo": undo, "dot": lambda r: cnt(r) + ".", "search": search, "substitute": substitute, "macro": macro, "marks": marks}
NAMES = list(FAMILIES)


def any_of(r, names):
    f = r.choice(names)
    return [f, FAMILIES[f](r)]


def case(seed, i):
    """Text, commands as [family, keys], place of the focus command, and the keys to type. One case in five stops at a random key."""
    r = random.Random("%s/%d" % (seed, i))
    focus = NAMES[i % len(NAMES)]
    before = [any_of(r, NAMES) for _ in range(r.randint(0, 5))]
    cmds = before + [[focus, FAMILIES[focus](r)]] + [any_of(r, NAMES) for _ in range(r.randint(0, 3))]
    keys = "".join(k for _, k in cmds)
    if r.random() < 0.2:
        t = tokens(keys); keys = "".join(t[:r.randint(1, len(t))])
    return {"i": i, "text": text(r), "cmds": cmds, "at": len(before), "focus": focus, "keys": keys}
