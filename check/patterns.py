"""Patterns with texts in which they match: some that a person types, and random ones made from the items that adrs/engine.md lists as in."""
import random

# What it is for, the text, the pattern as it stands behind a slash, and what a substitute puts in its place.
REAL = [
    ("a word", "the cat sat\nconcat the cat\n", r"cat", "dog"),
    ("a whole word", "cat concat cat's\ncategory cat\n", r"\<cat\>", "dog"),
    ("blanks at the end", "one  \ntwo\t\nthree\n \n", r"\s\+$", ""),
    ("blank lines", "a\n\n\n\nb\n\nc\n", r"^\n\{2,}", r"\r"),
    ("an IP address", "from 10.0.0.12 to 192.168.1.1:80\nv1.2.3\n", r"\d\{1,3}\(\.\d\{1,3}\)\{3}", "<&>"),
    ("a quoted string", 'say "hi" and "you"\nx = "";\n', r'"[^"]*"', "'x'"),
    ("the shortest quoted string", 'say "hi" and "you"\n', r'".\{-}"', "[&]"),
    ("an email", "mail jo.ann@example.org or bob@x.io.\n", r"[a-z.]\+@[a-z]\+\.[a-z]\+", r"\U&"),
    ("a number in very magic", "a 12 b -3.50 c 7\n", r"\v-?\d+(\.\d+)?", "<&>"),
    ("alternatives in very magic", "foo bar baz foobar\n", r"\v<(foo|baz)>", r"{\1}"),
    ("repeated groups in very magic", "abab ab ababab\n", r"\v(ab){2,3}", "<&>"),
    ("a function name", "def load(x):\n    def save_all(y):\n", r"def \zs\w\+\ze(", "f_&"),
    ("two words swapped", "first second third\nx y\n", r"\(\w\+\) \(\w\+\)", r"\2 \1"),
    ("the same word twice", "it is is a the the test\n", r"\<\(\w\+\) \1\>", r"\1"),
    ("any case", "Error error ERROR\n", r"\cerror", "e"),
    ("plain text", "a.b axb a*b [x]\n[x] a.b\n", r"\Va.b", "_"),
    ("a name before an equals sign", "x = 1\n  long_name = 2\n", r"^\s*\zs\w\+\ze\s*=", "[&]"),
    ("a comment", "x = 1 // one\n// two\n", r"\s*\/\/.*$", ""),
    ("not followed by", "foobar foobaz foo\n", r"foo\(bar\)\@!", "X"),
    ("followed by", "foobar foobaz foo\n", r"foo\(ba[rz]\)\@=", "X"),
    ("over a line end", "one\ntwo three\nfour\n", r"\w\+\n\w\+", "<&>"),
    ("a block comment", "a /* b\n c */ d /* e */\n", r"\/\*\_.\{-}\*\/", ""),
    ("a hexadecimal number", "0xFF 0x1g 255 0xab\n", r"0x\x\+\>", "H"),
    ("words in capitals", "The NASA and EU Law\n", r"\<\u\{2,}\>", r"\L&"),
    ("a list item", "- one\n* two\n+ three\n", r"^[-*+] ", "o "),
    ("letters that are not English", "naïve über 日本語 é\n", r"[^a-z ]\+", "<&>"),
    ("the end of a sentence", "One. Two! Three?\n", r"[.!?]\s*", r"&\r"),
    ("class names", "a1 B2_c\tD\n", r"[[:upper:][:digit:]_]\+", "<&>"),
]

ATOMS = ["a", "a", "b", "b", "ab", "1", " ", ".", ".", "é", r"\w", r"\s", r"\d", r"\a", r"\l", r"\u", r"\x", r"\o", r"\h", r"\k", r"\W", r"\S", r"\D", r"\A", r"\L", r"\U", r"\X", r"\O", r"\H", r"\K",
         r"\_s", r"\_.", r"\_w", r"\_[ab]", r"\_[^a]", r"\n", "[ab]", "[^a]", "[a-c]", "[]a]", "[b-]", r"[a\n]", r"[\]b]", "[[:alpha:]]", "[^[:space:]]", "[[:digit:]x]", r"\.", r"\t", "~"]
PLACES = ["^", "$", r"\<", r"\>", r"\zs", r"\ze", r"\_^", r"\_$"]
MANY = ["", "", "", "", "*", "*", r"\+", r"\=", r"\?", r"\{2}", r"\{1,2}", r"\{,2}", r"\{1,}", r"\{-}", r"\{-1,}", r"\{-,2}", r"\{-1,2}"]


def branch(r, depth, groups):
    out = r.choice(PLACES) if r.random() < 0.15 else ""
    for _ in range(r.choice([1, 1, 2, 2, 3])):
        k = r.random()
        if depth and k < 0.25:
            catches = r.random() < 0.7 and groups[0] < 9
            groups[0] += catches
            n = groups[0]
            out += (r"\(" if catches else r"\%(") + branches(r, depth - 1, groups) + r"\)"
            if catches: groups[1].append(n)
            out += r.choice(MANY + [r"\@=", r"\@!"])
        elif groups[1] and k < 0.32: out += "\\%d" % r.choice(groups[1])
        else: out += r.choice(ATOMS) + r.choice(MANY)
        if r.random() < 0.1: out += r.choice(PLACES)
    return out


def branches(r, depth, groups): return r"\|".join(branch(r, depth, groups) for _ in range(r.choice([1, 1, 1, 2])))


def very_magic(p):
    """The same items as \v has them. Only for patterns without a set, a ~ or a backslash that stands for itself."""
    out, i = r"\v", 0
    while i < len(p):
        if p[i] == "\\" and p[i + 1] in "()|+=?{<>@%": out += p[i + 1]; i += 2
        elif p[i] == "\\": out += p[i:i + 2]; i += 2
        else: out += p[i]; i += 1
    return out


def text(r): return "\n".join("".join(r.choice(["a", "a", "a", "b", "b", "ab", "A", "B", "1", "1", " ", " ", "_", ".", "é", "c", "-", "x]", "\t", "日"]) for _ in range(r.randint(0, 12))) for _ in range(r.randint(1, 5))) + "\n"


def keys(p): return p.replace("<", "<lt>")


def real():
    for what, t, p, new in REAL:
        for n in range(3): yield {"id": "%s, found %d times" % (what, n + 1), "text": t, "keys": "/" + keys(p) + "<CR>" + "n" * n}
        yield {"id": what + ", backwards", "text": t, "keys": "G$?" + keys(p.replace("?", r"\?")) + "<CR>n"}
        yield {"id": what + ", put in place", "text": t, "keys": ":%s/" + keys(p) + "/" + keys(new) + "/g<CR>"}


def case(seed, i):
    r = random.Random("%s/%d" % (seed, i))
    p = branches(r, 2, [0, []])
    if r.random() < 0.15 and not any(x in p for x in "[~."): p = very_magic(p)
    p = r.choice([""] * 8 + [r"\c", r"\C"]) + p
    t = text(r)
    before = ":s/^/b/<CR>" if "~" in p else ""  # what ~ stands for
    k = r.random()
    if k < 0.35: do = "/" + keys(p) + "<CR>" + "n" * r.randint(0, 3)
    elif k < 0.5: do = "G$?" + keys(p.replace("?", r"\?")) + "<CR>" + "n" * r.randint(0, 2)
    else: do = ":%s/" + keys(p) + "/" + r.choice(["[&]", "[&]", r"(\1)", r"\u&", ""]) + "/" + r.choice(["g", "g", "g", "", "gi"]) + "<CR>"
    return {"id": "pattern %s of seed %s" % (i, seed), "text": t, "keys": before + do}
