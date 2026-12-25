"""Draws the pictures of WALKTHROUGH.md by doing what the page says: python3 docs/walkthrough/render.py [part of a picture's name].

Under each step of the tour, a `sh` block is run, the lines of a `keys` block are typed into the real program on a pseudo-terminal, and
the picture that follows shows the screen before the first line and after each one. So the page and its pictures cannot tell different
stories. A line of keys that starts with $ and a blank is a command for a second pane. Only the diagram is drawn from here."""
import html, os, re, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE + "/../../check")
import pictures, tui
from pictures import H, W

ROOT = tui.DIR = tui.ROOT  # the program runs where the reader stands
PAGE, INK, DIM, PURPLE, BLUE, PINK = "#1e1430", "#e6e6e6", "#b0b0ba", "#a870ff", "#00b0ff", "#ff5e87"
ONLY = sys.argv[1] if len(sys.argv) > 1 else ""


def save(name, w, h, inside):
    with open("%s/%s" % (HERE, name), "w") as f:
        f.write('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 %d %d" width="%d" height="%d" font-family="Menlo, monospace" font-size="%d">'
                '<rect width="%d" height="%d" fill="%s"/>%s</svg>\n' % (w, h, w, h, pictures.SIZE, w, h, PAGE, inside))
    print(name)


def frames(name, shots):
    """The screens beside each other, two in a row, each under the keys that led to it."""
    gap, top = 16, 30
    w, h = max(s[1] for s in shots) * W + gap, max(s[2] for s in shots) * H + top + gap
    out = []
    for n, (label, tw, th, inside) in enumerate(shots):
        out.append('<g transform="translate(%d %d)"><text x="0" y="-9" fill="%s" font-size="13">%s</text><rect x="-4" y="-2" width="%d" height="%d" rx="4" fill="#0c0c10"/>'
                   '<g shape-rendering="crispEdges">%s</g></g>' % (gap + n % 2 * w, top + n // 2 * h, DIM, html.escape(label), tw * W + 8, th * H + 4, inside))
    save(name, gap + min(len(shots), 2) * w, (len(shots) + 1) // 2 * h, "".join(out))


def shell(commands):
    r = subprocess.run(["bash", "-e", "-c", commands], cwd=ROOT, capture_output=True, text=True, timeout=900)
    if r.returncode: raise SystemExit("%s\n%s%s" % (commands, r.stdout, r.stderr))
    return r.stdout.rstrip("\n").split("\n")


def session(name, commands, keys):
    """Starts the program as the last command says, types the lines and keeps each screen."""
    before, last = commands.rstrip().rpartition("\n")[::2]
    if last == "make look": before, target, size = "mkdir -p tmp && cp tui/sample.txt tmp/look.txt", "tmp/look.txt", (80, 24)
    else: target, size = re.fullmatch(r"make run FILE=(\S+)", last)[1], (60, 11)
    shell(before)
    m = tui.Modal(target, size=size, env={} if "plain" in name else {"PH_PANE": "1"})
    m.ready(); m.settle()
    shots = [("before", *size, pictures.cells(m.term))]
    for line in keys.split("\n"):
        if line.startswith("$ "): shell(line[2:])
        else: m.type(line); m.settle()
        shots.append((line, *size, pictures.cells(m.term)))
    m.p.kill(); m.end()
    frames(name, shots[1:] if "look" in name else shots)


def output(name, lines):
    term = tui.Term(max(map(len, lines)) + 1, len(lines)); term.main = False
    for term.y, line in enumerate(lines):
        term.x = 0
        for c in line: term.put(c)
    term.shape, term.x = 2, -1  # no cursor
    frames(name, [("what it prints", term.w, term.h, pictures.cells(term))])


with open(ROOT + "/WALKTHROUGH.md") as f: page = f.read()
for step in page.split("\n### ")[1:]:
    commands = keys = None
    for kind, block, picture in re.findall(r"^```(sh|keys)\n(.*?)\n```$|^!\[.*?\]\(docs/walkthrough/(.*?)\)$", step.split("\n## ")[0], re.M | re.S):
        if kind == "sh": commands = block
        elif kind == "keys": keys = block
        elif ONLY not in picture: pass
        elif keys: session(picture, commands, keys)
        else: output(picture, shell(commands))
