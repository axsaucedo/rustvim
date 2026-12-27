"""Fresh cases. case(seed, i, rows, phase) is always the same case.

A case is one string of keys in which every part that can go without breaking the rest is wrapped in OPEN and SHUT. The shrinker drops
such parts, so a shrunk case is still one that this file could have made and never holds a hazard."""
import csv, os, random, re
from nvim import ROOT, tokens

OPEN, SHUT = "\x02", "\x03"
INDEX = ROOT + "/.github/adrs/001-modal-editor-core/research/spikes/command-index/commands.tsv"
PHASE = {f: p for p, fs in {2: "motion motion-block find-char operator insert register undo repeat", 3: "text-object visual", 4: "search substitute macro mark"}.items() for f in fs.split()}


def rows():
    """The rows of version 1: mode, keys, family and the phase in which the row can work."""
    out = []
    for r in csv.DictReader(open(INDEX), delimiter="\t", quoting=csv.QUOTE_NONE):
        if r["family"] in PHASE:
            out.append((r["mode"], r["keys"], r["family"], max(PHASE[r["family"]], 3 if r["mode"] == "visual" else 0)))
    return out


def plain(marked): return marked.replace(OPEN, "").replace(SHUT, "")
def opt(s): return OPEN + s + SHUT if s else ""
def lt(s): return s.replace("<", "<lt>")


# --- texts ---
WORDS = "foo bar baz one two three a I x of the end word item_2 foo.bar x-y don't 7 42 -3 0x1f é ñandú über 日本 語 🙂 naïve == -> Is Yes Two".split() + ["e" + chr(0x301) + "a"]
WRAPS = ['(%s)', '((%s) b)', 'f(%s, b)', '[%s]', '{ %s }', '{%s}', '"%s"', "'%s'", '`%s`', '<b>%s</b>', '<p>a <i>%s</i></p>', '<%s>', '()', '""', 'a[(%s)]']


def words(r, n): return "".join(r.choice(WORDS) + r.choice([" "] * 9 + ["  ", ", ", ". ", "! ", "\t"]) for _ in range(r.randint(1, n))).rstrip()
def wrapped(r): w = r.choice(WRAPS); return w.replace("%s", words(r, 3))


def line(r, kind):
    if kind == "prose": return words(r, 9) + r.choice(["", ".", ".", "?", ".)"])
    if kind == "code": return r.choice(["", "  ", "    ", "\t", "\t\t", " \t"]) + r.choice(["if (%s) {", "x = %s;", "f(%s)", "}", "return [%s]", "%s,", "# %s", "{ %s }"]).replace("%s", words(r, 3))
    if kind == "table": return r.choice(["\t", " | ", ",", "  "]).join(r.choice(WORDS) for _ in range(r.randint(2, 5)))
    return " ".join(r.choice([words(r, 2), wrapped(r)]) for _ in range(r.randint(1, 4)))


def text(r, kind=None):
    if r.random() < 0.03: return r.choice(["", "\n", " \n", "\n\n", "a"])
    if not kind and r.random() < 0.15: return made(r, r.choice("({[<t\"'pswW"))[0]
    out = []
    for _ in range(r.randint(1, 9)):
        k = r.random()
        if k < 0.13: out.append("")
        elif k < 0.16: out.append(r.choice([" ", "\t", "    "]))
        elif k < 0.21 and out: out.append(out[-1])
        else: out.append(line(r, kind or r.choice(["prose", "code", "table", "mixed", "mixed"])) + r.choice([""] * 9 + ["  "]))
    return "\n".join(out) + ("" if r.random() < 0.12 else "\n")


# --- texts made for one object: brackets in brackets, quotes with escapes, tags in tags, paragraphs, blanks ---
def nest(r, o, c, deep=2):
    """A pair of brackets with more inside, on one line or over several."""
    other = r.choice([p for p in ("()", "[]", "{}", "<>") if p[0] != o])
    parts = [r.choice([lambda: words(r, 3), lambda: nest(r, o, c, deep - 1) if deep else o + c, lambda: other[0] + words(r, 2) + other[1], lambda: "'%s'" % r.choice([o, c, o + c]), lambda: ""])() for _ in range(r.randint(1, 3))]
    if r.random() < 0.65: return o + r.choice([" ", ", ", ""]).join(parts) + c
    pad = r.choice(["\t", "  ", ""]) * (3 - deep)
    return o + r.choice(["", "", " "]) + "\n" + "\n".join(pad + p for p in parts) + "\n" + pad[:len(pad) * (2 - deep) // (3 - deep)] + c


def tag(r, deep=2):
    name = r.choice("b i p div a ul li x-y h1".split())
    inside = [r.choice([lambda: words(r, 3), lambda: tag(r, deep - 1) if deep else "x", lambda: tag(r, deep - 1) if deep else "", lambda: r.choice(["<br/>", "<br>", "<hr />", "a < b", "<!-- x -->"])])() for _ in range(r.randint(1, 3))]
    end = r.choice(["", "", " ", "\n", "\n\t"])
    return "<%s%s>%s%s%s</%s>" % (name, r.choice(["", "", ' class="x"', " id='a b'", ' href="a>b"', "\n  lang=é", ' a="1" b']), end, r.choice([" ", "", end]).join(inside), end, name if r.random() < 0.95 else name.upper())


def quoted(r, q):
    s = lambda: q + r.choice([words(r, 3), words(r, 2) + "\\" + q + words(r, 1), "", " ", " %s " % words(r, 1), "\\\\"]) + q
    return r.choice(["", "x = ", "\t"]) + r.choice([" ", ", ", " + ", "  "]).join(s() if r.random() < 0.7 else words(r, 2) for _ in range(r.randint(1, 4))) + r.choice(["", ";", "  "])


def blocks(r): return r.choice(["", "", "\n", " \n"]) + "".join("\n".join(line(r, r.choice(["prose", "code"])) or "x" for _ in range(r.randint(1, 3))) + r.choice(["\n\n", "\n\n", "\n\n\n", "\n \n", "\n\t\n\n"]) for _ in range(r.randint(2, 4)))
def sentences(r): return "".join(words(r, 4) + r.choice([". ", ".  ", "! ", "? ", ".\n", ".) ", '." ', ".')\n", "\n", ".\n\n", ". \n  "]) for _ in range(r.randint(2, 6)))
def blanks(r): return "".join(r.choice([r.choice(WORDS), "", "a.b", "--", "(x)"]) + r.choice([" ", " ", "  ", "   ", "\t", " \t ", "\n", "\n  "]) for _ in range(r.randint(3, 10)))


def made(r, k):
    """(text, place of the cursor) with the object of the key k, or None if k names none."""
    pair = next((p for p, ks in {"()": "()b", "{}": "{}B", "[]": "[]", "<>": "<>"}.items() if k in ks), None)
    a = r.choice(["", "", words(r, 2) + r.choice([" ", ""]), "\t", "f", line(r, "prose") + "\n"])
    if pair: o = nest(r, *pair)
    elif k == "t": o = tag(r)
    elif k in "\"'`": o = quoted(r, k)
    elif k in "psS": o = blocks(r) if k == "p" else sentences(r)
    elif k in "wW": o = blanks(r)
    else: return None
    if k in "ps" and r.random() < 0.5: a = ""
    z = r.choice(["", "", " " + words(r, 2), ";", " " + (nest(r, *pair) if pair else tag(r) if k == "t" else words(r, 1)), "\n" + line(r, "code")])
    # Mostly inside, where the object is, and now and then in front of it, behind it or on its first or last character.
    at = r.choice([0, len(a), len(a) + len(o) - 1, len(a) + len(o)] + [len(a) + r.randrange(len(o)) for _ in range(12)])
    t = a + o + z
    return t + ("" if r.random() < 0.1 or t.endswith("\n") else "\n"), min(at, len(t) - 1)


def place(t, at):
    """Keys that go to the character at this offset."""
    head = t[:at].split("\n")
    n = sum(ord(c) < 0x300 or ord(c) > 0x36F for c in head[-1])
    return opt("%dG" % len(head)) + (opt("0" + (str(n) if n > 1 else "") + "l") if n else opt("0"))


# --- commands. Each function returns marked keys that start and end in normal mode ---
REGS = "abcd"
MOVES = "h j k l 0 ^ $ w b e ge W B E gE G gg + - _ | g_ go gM { } ( ) % [( [{ ]) ]} <CR> <BS> <Space> <C-h> <C-n> <C-p> <C-j> <Up> <Down> <Left> <Right> <Home> <End>".split()
OBJECTS = [a + b for a in "ia" for b in ["w", "W", "s", "p", "(", ")", "b", "[", "]", "{", "}", "B", "<lt>", ">", "t", '"', "'", "`"]]
# Words that do no harm when a change failed and they run as commands.
TYPED = ["foo", "bar", "x", "a b", "two ", " ", "wet, ", "(b)", ".", "é", "日本", "X", "12", "e" + chr(0x301)]


def cnt(r): return opt(r.choice([""] * 5 + ["2", "2", "3", "4", "11"]))
def reg(r): return opt(r.choice([""] * 7 + ['"' + r.choice(REGS), '"' + r.choice("AB"), '"_', '"-', '"3', '"+', '"+', '"*']))
def char(r, t): return lt(r.choice([c for c in t if c not in "\n\t" and ord(c) < 0x300] or ["a"]))
def find(r, t): return r.choice("fFtT") + char(r, t)
def typed(r, n=3): return "".join(opt(r.choice(TYPED)) for _ in range(r.randint(1, n)))


def numbers(r, t):
    """Keys that put the cursor on or in front of a number, mostly one that they type first."""
    n = lambda: r.choice(["7", "-3", "007", "-010", "0x1f", "0XfF", "0x0A", "0b101", "0B1", "99", "0", "-1", "x-5", "2020-01-02", "18446744073709551615", "0x", "08", "a1b2"])
    return r.choice([goto(r, t, "0123456789"), "A " + n() + "<Esc>" + opt(r.choice(["0", "b", "h"])), "I" + n() + " " + n() + " <Esc>" + opt("jA " + n() + "<Esc>k") + opt(r.choice(["0", "w"]))])


def inserted(r, n=4):
    """Text with the keys that only insert mode knows. Only behind a command that cannot fail."""
    keys = ["<CR>", "<CR>", "<Tab>", "<BS>", "<BS>", "<C-h>", "<C-w>", "<C-u>", "<C-t>", "<C-d>", "<C-e>", "<C-y>", "<Left>", "<Right>", "<Up>", "<Home>", "<End>", "<Del>",
            "<C-g>u", "<C-v>065", "<C-v><Tab>", '<C-r>"', "<C-r>a", "<C-r>+", "<C-o>x", "<C-o>0", "<C-o>dw", "<C-o>2l"]
    return "".join(opt(r.choice(TYPED if r.random() < 0.65 else keys)) for _ in range(r.randint(1, n)))


def goto(r, t, want=None):
    """Keys that go to a place in t: on a character of want if there is one."""
    ls = t.split("\n")[:-1] if t.endswith("\n") else t.split("\n")
    at = [(i, j) for i, l in enumerate(ls) for j, c in enumerate(l) if (c in want if want else c > " ")]
    i, j = r.choice(at) if at else (0, 0)
    return place(t, sum(len(l) + 1 for l in ls[:i]) + j)


def motion(r, t, ph):
    k = r.random()
    if k < 0.7: return cnt(r) + r.choice(MOVES)
    if k < 0.9 or ph < 4: return cnt(r) + find(r, t)
    return look(r, t) if k < 0.95 else r.choice("'`") + r.choice("ab.[]^")


def target(r, t, ph):
    if ph >= 3 and r.random() < 0.4: return cnt(r) + r.choice(OBJECTS)
    return opt(r.choice([""] * 12 + ["v", "V", "<C-v>"])) + motion(r, t, ph)


def change(r, t, ph):
    k = r.randint(0, 11)
    if k == 0: return reg(r) + cnt(r) + "d" + target(r, t, ph)
    if k == 1: return "c" + target(r, t, ph) + typed(r) + "<Esc>"
    if k == 2: return cnt(r) + r.choice("iaIAoO") + inserted(r) + "<Esc>"
    if k == 3: return reg(r) + cnt(r) + r.choice(["dd", "x", "X", "D", "x", "dw"])
    if k == 4: return cnt(r) + r.choice(["J", "gJ", "~", ">>", "<lt><lt>", "g~~", "gUU", "guu"])
    if k == 5: return "r" + r.choice(["x", "é", "<CR>"])
    if k == 6: return cnt(r) + r.choice(["cc", "S", "C", "s"]) + inserted(r) + "<Esc>"
    if k == 7: return yank(r, t, ph) + cnt(r) + r.choice(["p", "P", "gp", "gP", "]p", "[p"])
    if k == 8: return r.choice(["g~", "gu", "gU", ">", "<lt>"]) + target(r, t, ph)
    if k == 9: return cnt(r) + "R" + typed(r) + "<Esc>"
    if k == 10: return reg(r) + cnt(r) + r.choice("pP")
    return "ciw" + typed(r) + "<Esc>" if ph >= 3 else "cw" + typed(r) + "<Esc>"


def yank(r, t, ph): return reg(r) + r.choice(["yy", "yw", "y$", "Y", "ye", "2yy", "y" + target(r, t, ph)])
def area(r, t, ph, v=None): return (v or r.choice(["v", "v", "V", "<C-v>"])) + "".join(opt(r.choice([motion(r, t, 2), r.choice(["j", "l", "e", "2l", "o", "$", "O", "k"])])) for _ in range(r.randint(1, 3)))


def on_area(r):
    k = r.random()
    if k < 0.25: return r.choice(["c", "s", "C", "S", "R"]) + typed(r) + "<Esc>"
    if k < 0.35: return r.choice("IA") + typed(r) + "<Esc>"
    return reg(r) + cnt(r) + r.choice(["d", "y", "x", "X", "D", "Y", "J", "gJ", "~", "u", "U", ">", "<lt>", "p", "P", "rx", "<Esc>", "g~", "gu", "gU"])


def pattern(r, t):
    w = re.findall(r"\w+", t) or ["foo"]
    a, b = r.choice(w), r.choice(w)
    return lt(r.choice([a, a, a[:1], a[:2], "\\<" + a + "\\>", a + "\\|" + b, "[aeiou]", "\\s\\+", "\\d\\+", "\\w\\+", "^", "$", "\\(o\\)\\1", "\\v(" + a[:1] + "|" + b[:1] + ")+", a[:1] + "\\zs.",
                        "\\c" + a.upper(), "\\w\\{2}", "\\w\\{-1,}", "[^a-z ]", "[[:upper:]]", a[:1] + ".*", ".$", "^\\s*", "\\u", "\\n", "\\(" + a + "\\)\\@!\\w", "\\V" + a, "zqz"]))


def look(r, t):
    c = r.choice("//?")
    return c + pattern(r, t) + opt(c + r.choice(["e", "s+1", "b-1", "+1", "-1", "e-1", "e+1"]) if r.random() < 0.2 else "") + "<CR>"


def sub(r, t, where=None, tail=None):
    where = r.choice(["", "", "%", "%", "1,3", ".,+2", ".,$", "2"]) if where is None else where
    s = "/" + r.choice([pattern(r, t)] * 6 + [""]) + "/" + r.choice(["", "X", "&&", "\\0-", "\\u&", "[\\1]", "~", "a\\rb", "é", "\\U&\\E.", "\\&", "\\t"])
    return ":" + opt(where) + "s" + s + "/" + opt(r.choice(["", "g", "g", "i", "ge", "n", "I", "gi"]) if tail is None else tail) + "<CR>"


def matches(r, t):
    """Asks where a pattern matches, or the last one. Neovim's answer is by line, so no pattern here looks over a line end."""
    p = r.choice([pattern(r, t).replace("<lt>", "<")] * 3 + ["", "", "x*", "$", "\\cTHE"])
    if "\\n" in p or "\\_" in p: p = ""
    n = t.count("\n") + 1
    return "<matches %d %d%s>" % (*r.choice([(1, 99), (1, n), (2, 3), (0, 2), (r.randint(1, n), r.randint(1, n + 1))]), " " + p.encode().hex() if p else "")


def macro(r, t, ph, q=None):
    use, q = not q, q or r.choice(REGS)
    body = "".join(opt(any_of(r, t, min(ph, 3))) for _ in range(r.randint(1, 3)))
    # One in eight calls itself and ends at the first command that fails, which is what such macros are for.
    if r.random() < 0.12: return "q" + q + "q" + "q" + q + body + r.choice(["j", "w", "fo"]) + "@" + q + "q" + "@" + q
    return "q" + q + body + "q" + (opt(motion(r, t, 2)) + opt(cnt(r) + "@" + q) if use else "")


def any_of(r, t, ph):
    k = r.randint(0, 9 if ph < 3 else 12 if ph < 4 else 18)
    if k < 6: return change(r, t, ph)
    if k < 8: return motion(r, t, ph)
    if k < 9: return yank(r, t, ph)
    if k < 10: return change(r, t, ph) + "u"
    if k < 13: return area(r, t, ph) + on_area(r)
    if k < 15: return look(r, t)
    if k < 17: return sub(r, t)
    return "m" + r.choice(REGS) if k < 18 else macro(r, t, 2)


# --- the command under test ---
def name(k):
    """The keys that a row of the index stands for."""
    k = re.sub(r"CTRL-(.)", lambda m: "<C-%s>" % m[1].lower(), k).replace(" ", "")
    return k if re.search(r"<[A-Z][^<>]*>", k) else lt(k)


def fill(r, t, k, ph):
    """The keys of a row with its placeholders filled in."""
    k = k.replace("CTRL-V {char}", "CTRL-V " + r.choice(["<Esc>", "<Tab>", "x", "<CR>"])).replace("{number}", r.choice(["065", "u00e9", "x41", "9"]))
    parts = {"{char}": lambda: char(r, t), "{motion}": lambda: target(r, t, ph), "{register}": lambda: r.choice(['"', "a", "0", "-", "+", "*"]), "{regname}": lambda: r.choice(['"', "a", "0", "+"]),
             "{a-z}": lambda: "a", "{mark}": lambda: "a", "{a-zA-Z0-9}": lambda: "a", "{A-Za-z}": lambda: r.choice("abA"), '{0-9a-zA-Z"}': lambda: r.choice("abA5"), "{pattern}": lambda: pattern(r, t)}
    whole = re.split(r"(\{[^{}]+\})", k)
    return "".join(parts[p]() if p in parts else "" if p == "{count}" else name(p) for p in whole)


def focus(r, t, row, ph):
    """(keys before that make the command meaningful, the command, the rest of what it began)."""
    mode, k, family, _ = row
    keys = fill(r, t, k, ph)
    if mode == "insert":
        pre = r.choice([yank(r, t, 2), change(r, t, 2)]) if family == "register" or k in ("CTRL-A", "CTRL-@", "CTRL-V", "CTRL-Q") else ""
        if k in ("CTRL-A", "CTRL-@"): pre = "i" + typed(r) + "<Esc>" + opt("j")
        if family == "register": pre = r.choice(["yy", "yw", '"ayw', '"ayy', "dw", "y$"]) + opt("j")
        if k in ("CTRL-Q", "CTRL-V"): keys += r.choice(["065", "<Tab>"])
        if k == "CTRL-O": keys += r.choice(["x", "dw", "0", "D", "2l", "p", "~", "$", "b"])
        if k == "^ CTRL-D": keys += "<CR>"
        # It only shows in how many steps of undo there are, with text on both sides of a cursor key.
        if k == "CTRL-G U": return pre + OPEN + cnt(r) + r.choice("iaAoI") + r.choice(TYPED), keys, r.choice(["<Left>", "<Left>", "<Right>"]) + r.choice(TYPED) + typed(r, 2) + "<Esc>" + SHUT
        enter = r.choice("iaAoI") if k not in ("CTRL-D", "CTRL-T", "0 CTRL-D", "^ CTRL-D") else r.choice("Aoia")
        # The entry holds the rest together: it and its Escape go or stay as one.
        pre += OPEN + cnt(r) + enter + "".join(opt(x) for x in ([r.choice(TYPED)] if r.random() < 0.7 else []))
        ends = k in ("CTRL-C", "<Esc>", "CTRL-[", "CTRL-@")
        return pre, keys, ("" if ends else typed(r, 2) + "<Esc>") + SHUT
    if mode == "operator-pending" or mode == "text-object":
        op = r.choice(["d", "d", "y", "c", "gU", ">", "g~"])
        if mode == "operator-pending": keys += motion(r, t, 2)
        return "", (reg(r) if op in "dyc" else "") + op + cnt(r) + keys + (typed(r) + "<Esc>" if op == "c" else ""), ""
    if mode == "visual":
        v = area(r, t, ph)
        if family == "text-object": return r.choice(["v", "v", "v", "V", "<C-v>"]) + opt(r.choice(["", "", "l", "e"])), cnt(r) + keys, opt(r.choice(["d", "y", "<Esc>", "U"]))
        pre = ""
        if k in ("p", "P"): pre = r.choice(["yy", "yw", "y$", "<C-v>jly", '"ayw']) + goto(r, t)
        if k == "@" or k == "Q": pre, v = "qa" + r.choice(["x", "Ax<Esc>", "0dw", "~", "Ix<Esc>"]) + "q", "V" + opt(r.choice(["j", "2j", "k"])); keys = "@a" if k == "@" else "Q"
        if k == "gv": pre = area(r, t, ph) + "<Esc>" + goto(r, t)
        if k in "AI": v = "<C-v>" + opt(r.choice(["j", "2j", "k"])) + opt(r.choice(["l", "e", "$", "2l", "h"]))
        if k == "O": v = "<C-v>" + r.choice(["jl", "2jl", "kh", "je"])
        if k == ":": keys = sub(r, t, "")
        if k == "r": keys += r.choice(["x", "é", "<CR>"])
        if k[-6:] in ("CTRL-A", "CTRL-X"): pre, keys = numbers(r, t), cnt(r) + keys
        if k in ("c", "s", "C", "S", "R", "A", "I"): keys += typed(r) + "<Esc>"
        elif k in ("d", "x", "D", "X", "y", "Y", "p", "P"): keys = reg(r) + keys
        elif k in ("<", ">"): keys = cnt(r) + keys
        return pre + v, keys, "" if k not in ("o", "O", "$", "v", "V", "CTRL-V", "gv") else opt(motion(r, t, 2)) + opt(r.choice("dy~"))
    if mode == "command-line":
        w = lt((re.findall(r"\w\w+", t) or ["foo"])[0])
        pre = "yiw" if "regname" in k else ""
        pre += r.choice("//?") + r.choice([w[:2], w, "zq " + w[:1], "a ", ""])
        if k in ("CTRL-V", "CTRL-Q"): keys += "065"
        ends = k in ("CTRL-C", "<Esc>", "CTRL-[", "<CR>", "CTRL-M", "<NL>", "CTRL-J")
        return pre, keys, "" if ends else opt(r.choice(["", w[:1]])) + "<CR>"
    if mode == "ex":
        if k == ":{range}": return "", sub(r, t, r.choice(["1", ".", "$", "%", "1,2", ".,$", ".,.+1", "1,/" + pattern(r, t) + "/", "/" + pattern(r, t) + "/", "$-1,$", "2;+1"])), ""
        if k == ":s": return "", sub(r, t), ""
        if k in (":g", ":v"):
            c = r.choice("//////#,;+=@")
            pat = r.choice([pattern(r, t)] * 8 + [""]).replace(c, "") if c != "/" else r.choice([pattern(r, t)] * 8 + [""])
            where = r.choice(["", "", "", "%", "1,2", "1,$", ".,+1", ".", "2", "1,/" + pattern(r, t) + "/"])
            cmd = r.choice(["d", "d", "d", "d a", "delete", ".,+1d", "-1d", "d 2", sub(r, t, "")[1:-4], sub(r, t, "")[1:-4], "s/" + r.choice(["", "a", "\\w"]) + "/X/ge", "s//[&]/", "", "", "+1"])
            name = {":g": ["g", "g", "g", "global", "g!", "gl"], ":v": ["v", "v", "vglobal", "vg"]}[k]
            return opt(look(r, t)), ":" + opt(where) + r.choice(name) + c + pat + c + cmd + "<CR>", opt("u")
        if k == ":d":
            where = r.choice(["", "", "%", "1", "2", "$", ".", "1,2", "2,3", ".,$", ".,+1", "-1,.", "2;+1", "/" + pattern(r, t) + "/", "1,/" + pattern(r, t) + "/", "'a,.", "9", "0", "0,1"])
            tail = opt(" " + r.choice(["a", "b", "A", '"', "_", "-", "5"])) + opt(r.choice([" ", ""]) + r.choice(["1", "2", "3", "9", "0"])) + opt(r.choice([" !", " a x", " 2 2"]) if r.random() < 0.05 else "")
            return opt(r.choice(["yy", '"ayw', "maj"])), ":" + opt(where) + r.choice(["d", "d", "d", "de", "delete", " d"]) + tail + "<CR>", ""
        return sub(r, t) + opt("j"), ":" + opt(r.choice(["", "%", "1,2"])) + lt(k[1:]) + opt(r.choice(["", "", "g"]) if k != ":&&" else "") + "<CR>", ""
    # Normal mode, its g and z commands and brackets.
    if k in "123456789": return "", k + r.choice("lwxjhe"), ""
    if k == "{count}%": return "", r.choice(["1", "25", "50", "77", "100", "120"]) + "%", ""
    if k == "{count}<Del>": return "", r.choice("123") + "2<Del>x", ""
    if k == "{count}:": return "", r.choice("123") + sub(r, t, ""), ""
    if k == ":": return "", sub(r, t), ""
    if family in ("motion", "motion-block"): return "", (r.choice(["d", "c", "y", "gU", ">"]) if r.random() < 0.3 else "") + cnt(r) + keys, ""
    if k in (",", ";"): return cnt(r) + find(r, t), cnt(r) + keys, ""
    if family == "find-char": return "", (r.choice("dcy") if r.random() < 0.25 else "") + cnt(r) + keys, ""
    if family == "undo":
        pre = change(r, t, ph) + "".join(opt(change(r, t, ph)) for _ in range(r.randint(0, 3)))
        if k == "U": pre = "".join(opt(r.choice(["x", "~", "rx", "ax<Esc>", "dw", "D", "P"])) for _ in range(r.randint(1, 4)))
        if k == "CTRL-R": pre += r.choice(["u", "2u", "uu", "3u"])
        return pre, ("" if k == "U" else cnt(r)) + keys, ""
    if family == "repeat": return change(r, t, ph) + opt(motion(r, t, 2)), cnt(r) + keys, ""
    if family == "register":
        if k == '"{register}': return "", '"' + r.choice('abA_-3"0') + r.choice(["yy", "dw", "dd", "x", "p", "yw", "P"]), ""
        if k in ("y{motion}", "yy", "Y", "zy"):
            if k == "zy": return "", r.choice(["<C-v>" + r.choice(["j", "2j", "jl"]) + opt("$") + "zy", "zyw"]), ""
            return "", reg(r) + cnt(r) + keys, ""
        y = r.choice(["yy", "2yy", "yw", "y$", "dd", "dw", "<C-v>jly", "<C-v>j$y", "yyx"] if k[0] != "z" else ["<C-v>jey", "<C-v>j$y", "yy"])
        if k[0] in "[]": y = r.choice(["yy", "yy", "2yy", "dd", "yw"])
        return y + goto(r, t), cnt(r) + keys, ""
    if k in ("CTRL-A", "CTRL-X"): return numbers(r, t), cnt(r) + keys, ""
    if family == "operator" or family == "insert":
        tail = typed(r) + "<Esc>" if k in ("c{motion}",) else inserted(r) + "<Esc>" if k in ("C", "S", "cc", "s", "A", "I", "O", "R", "a", "i", "o", "gI", "gi", "<Insert>") else ""
        pre = "i" + typed(r) + "<Esc>" + goto(r, t) if k == "gi" and r.random() < 0.8 else ""
        return pre, (reg(r) if k[0] in "cdCDSXsx" else "") + cnt(r) + keys + tail, ""
    if family == "visual":
        if k == "gv": return area(r, t, ph) + r.choice(["<Esc>", "y", "d"]) + goto(r, t), keys, opt(r.choice(["d", "y", "o"]))
        return "", keys + opt(motion(r, t, 2)), opt(on_area(r))
    if family == "search":
        pre = look(r, t) if k in ("n", "N", "gn", "gN", "/<CR>", "?<CR>") else ""
        if k in ("gn", "gN"): keys = r.choice(["d", "", "c", "y"]) + keys; keys += typed(r) + "<Esc>" if keys[0] == "c" else ""
        elif k[0] in "/?": keys = r.choice(["", "", "d", "y"]) + cnt(r) + keys
        else: keys = cnt(r) + keys
        return pre, keys, opt(matches(r, t))
    if family == "substitute": return sub(r, t) + opt(r.choice(["j", "k", "x", "u"])), keys, ""
    if family == "macro":
        if k[0] == "q" and len(k) > 1: return "", keys, opt(change(r, t, 2)) + "q@" + keys[1].lower()
        if k == "q": return "qa" + change(r, t, 2), "q", opt(motion(r, t, 2)) + "@a"
        return macro(r, t, ph, "a") + ("@a" if k == "@@" else "") + opt(motion(r, t, 2)), cnt(r) + keys, ""
    # Marks and jumps.
    if k[0] == "m": return "", keys, opt(motion(r, t, 2)) + r.choice("'`") + keys[1]
    jump = r.choice(["G", "gg", "2G", look(r, t)])
    cut = opt(r.choice(["dd", "2dd", "Gdd", "dk", "3dd"]))  # jumps move with deleted lines
    if k == "CTRL-O": return jump + opt(r.choice(["G", "gg", "3G"])) + cut, cnt(r) + keys, ""
    if k in ("<Tab>", "CTRL-I"): return jump + opt("gg") + cut + r.choice(["<C-o>", "<C-o><C-o>"]), keys, ""
    pre = "ma" + r.choice([motion(r, t, 2), goto(r, t), change(r, t, 2)]) if "a" in keys else ""
    if k[-1] in "<>": pre = area(r, t, ph) + "<Esc>" + goto(r, t)
    if k[-1] in "[]" and k[0] in "'`": pre = r.choice([change(r, t, 2), yank(r, t, 2)]) + goto(r, t)
    if k in ("''", "``"): pre = jump
    if k[0] in "[]": pre = "ma" + goto(r, t) + "mb" + goto(r, t)
    return pre, (r.choice("dyc") if r.random() < 0.2 and k[0] != "g" else "") + keys, ""


STEPS = (">>", "<<", ">{motion}", "<{motion}", ">", "<", "CTRL-T", "CTRL-D", "0 CTRL-D", "^ CTRL-D", "<Tab>", "o", "O", "<CR>", "]p", "[p", "cc", "S")
NEAR = {"(": "()", ")": "()", "b": "()", "{": "{}", "}": "{}", "B": "{}", "[": "[]", "]": "[]", "<": "<>", ">": "<>", "t": "<>/", '"': '"', "'": "'", "`": "`"}


def case(seed, i, row, phase):
    """{row, text, before, focus, after}. The surrounding commands come from phases up to the given one."""
    r = random.Random("%s/%s" % (seed, i))
    mode, k, family, ph = row
    ph = max(ph, phase)
    # What the command looks for. A bracket or a mark's name stands for a sentence or a paragraph where it moves by those.
    thing = k[-1] if family == "text-object" or mode == "bracket" else {"(": "s", ")": "s", "{": "p", "}": "p", "%": r.choice("([{")}.get(k[-1]) if family == "motion-block" or k[0] in "'`" else None
    found = made(r, thing) if thing and family in ("text-object", "motion-block", "mark") and r.random() < 0.7 else None
    t = found[0] if found else text(r, "mixed" if family == "text-object" and r.random() < 0.8 else None)
    before = "".join(opt(any_of(r, t, ph)) for _ in range(r.choice([0] * 8 + [1, 2] if found else [0, 0, 1, 1, 2])))
    # Now and then another width of the tab and the indent, and more often where the command is about one of them.
    r2 = random.Random("%s/%s/indent" % (seed, i))
    if os.environ.get("STEP") == "all" or r2.random() < (0.5 if k in STEPS else 0.12): before = opt("<indent %d %d>" % (r2.choice([1, 2, 3, 4, 4, 5, 8, 16]), r2.random() < 0.6)) + before
    before += place(*found) if found else goto(r, t, NEAR.get(k[-1]) if family == "text-object" and r.random() < 0.7 else "()[]{}" if family == "motion-block" and r.random() < 0.6 else None)
    pre, keys, after = focus(r, t, row, ph)
    # Now and then the host puts the cursor somewhere just before the command: in normal mode, in a selection or while text is typed.
    if mode != "command-line" and (os.environ.get("CLICK") == "all" or r2.random() < 0.1):
        ls = t.split("\n"); at = r2.randint(1, len(ls)); n = len(ls[at - 1].encode())
        pre += opt("<cursor %d %d>" % (r2.choice([at, at, at, 0, 99]), r2.choice([r2.randint(0, n + 1), r2.randint(0, n + 1), 0, n, 999])))
    # Now and then the clipboard has changed, or the host sets another register.
    if os.environ.get("CLIP") == "all" or r2.random() < (0.3 if family == "register" else 0.05):
        before = opt("<register %s %s>" % (r2.choice("++*a"), r2.choice(["two", "a b\n", "x\ny", "  1\n2\n", "é", "日本 \n"]).encode().hex())) + before
    if r.random() < 0.08:  # stop in the middle, or just behind the command, where nothing hides the mode
        n = len(tokens(plain(keys)))
        return {"row": row, "text": t, "before": balance(before + pre), "focus": "".join(tokens(plain(keys))[:r.randint(1, n)]), "after": ""}
    probes = [";", "p", "u", "x", "j", "iz<Esc>"] + (["gv", "gvd"] if ph >= 3 else []) + (["n", "''", "``x"] if ph >= 4 else []) + ["."] * 4
    for _ in range(r.randint(0, 3)):
        p = r.choice(probes)
        # Repeating what was never done is known to be nothing, and only a new Neovim can say so.
        if p != "." or re.search(r"[xXdpPJ~<>riaAoOIcCsSR]", plain(before + pre + keys)): after += opt(p)
    return {"row": row, "text": t, "before": before + pre, "focus": keys, "after": after}


# --- the shrinker ---
def spans(m):
    """(start, end) of every optional part, the largest first."""
    out, stack = [], []
    for i, c in enumerate(m):
        if c == OPEN: stack.append(i)
        elif c == SHUT: out.append((stack.pop(), i + 1))
    return sorted(out, key=lambda s: s[0] - s[1])


def balance(m):
    """Take out marks that have lost their partner."""
    stack, bad = [], set()
    for i, c in enumerate(m):
        if c == OPEN: stack.append(i)
        elif c == SHUT: stack.pop() if stack else bad.add(i)
    return "".join(c for i, c in enumerate(m) if i not in bad | set(stack))


def shrink(t, marked, bad):
    """The smallest text and keys that are still bad(text, keys)."""
    again = True
    while again:
        again = False
        for a, b in spans(marked):
            if bad(t, plain(marked[:a] + marked[b:])): marked = marked[:a] + marked[b:]; again = True; break
    end = "\n" if t.endswith("\n") else ""
    ls = (t[:-1] if end else t).split("\n")
    for split, join in ((lambda x: x.split("\n"), "\n"), (lambda x: re.findall(r"\s+|\w+|[^\w\s]", x), ""), (list, "")):
        parts = split("\n".join(ls)); size = max(1, len(parts) // 2)
        while size:
            i = 0
            while i < len(parts):
                less = parts[:i] + parts[i + size:]
                if less and bad(join.join(less) + end, plain(marked)): parts = less
                else: i += size
            size //= 2
        ls = join.join(parts).split("\n")
    return "\n".join(ls) + end, plain(marked)
