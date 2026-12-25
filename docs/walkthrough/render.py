"""Draws the pictures of WALKTHROUGH.md by doing what the page says: python3 docs/walkthrough/render.py [part of a picture's name].

Under each step of the tour, a `sh` block is run, the lines of a `keys` block are typed into the real program on a pseudo-terminal, and
the picture that follows shows the screen before the first line and after each one. So the page and its pictures cannot tell different
stories. A `sh` block between two of keys is for a second pane. The paths are those of the page, so the files of the tour lie in the
checkout that it names. Only the diagram is drawn from here."""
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
    root, what, target = re.fullmatch(r"make -C (\S+) (look|run)(?: FILE=(\S+))?", last).groups(); size = (60, 11)
    if what == "look": before, target, size = "mkdir -p {0}/tmp && cp {0}/tui/sample.txt {0}/tmp/look.txt".format(root), root + "/tmp/look.txt", (80, 24)
    shell(before)
    m = tui.Modal(target, size=size, env={} if "plain" in name else {"PH_PANE": "1"})
    m.ready(); m.settle()
    shots = [("before", *size, pictures.cells(m.term))]
    for line in keys.split("\n"):
        if line.startswith("$ "): shell(line[2:]); continue
        m.type(line); m.settle()
        if m.term.main: continue  # it left
        shots.append((line, *size, pictures.cells(m.term)))
    m.p.kill(); m.end()
    frames(name, shots[1:] if "look" in name else shots)


def output(name, lines):
    lines = [l.expandtabs() for l in lines[-24:]]
    term = tui.Term(max(map(len, lines)) + 1, len(lines)); term.main = False
    for term.y, line in enumerate(lines):
        term.x = 0
        for c in line: term.put(c)
    term.shape, term.x = 2, -1  # no cursor
    frames(name, [("the end of what it prints", term.w, term.h, pictures.cells(term))])


def diagram(name):
    """Which part talks to which. A dashed box is not in this repository."""
    out = []
    def box(x, y, w, h, colour, title, *lines, dashed=False):
        out.append('<rect x="%d" y="%d" width="%d" height="%d" rx="8" fill="#0c0c10" stroke="%s" stroke-width="1.5"%s/><text x="%d" y="%d" fill="%s" font-weight="bold">%s</text>'
                   % (x, y, w, h, colour, ' stroke-dasharray="6 5"' if dashed else "", x + 14, y + 26, colour, title))
        out.extend('<text x="%d" y="%d" fill="%s" font-size="13">%s</text>' % (x + 14, y + 48 + 19 * n, INK, l) for n, l in enumerate(lines))
    def arrow(points, *lines, at=(0, 0), both=False):
        out.append('<polyline points="%s" fill="none" stroke="%s" stroke-width="1.5" marker-end="url(#a)"%s/>' % (points, DIM, ' marker-start="url(#a)"' if both else ""))
        out.extend('<text x="%d" y="%d" fill="%s" font-size="12">%s</text>' % (at[0], at[1] + 16 * n, DIM, l) for n, l in enumerate(lines))
    out.append('<defs><marker id="a" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="8" markerHeight="8" orient="auto-start-reverse"><path d="M0 0L8 4L0 8z" fill="%s"/></marker></defs>' % DIM)
    box(24, 60, 236, 92, BLUE, "terminal program", "tui/, the command modal", "draws the screen, saves")
    box(24, 250, 236, 54, DIM, "one file on disk")
    box(24, 398, 236, 74, DIM, "any other Rust program", "a host of your own", dashed=True)
    box(440, 60, 230, 412, PURPLE, "engine", "engine/, a Rust library", "with no dependencies", "", "It holds all the state:", "  text and cursor", "  mode and selection", "  registers and marks", "  undo history", "  macros, last change", "  last search", "", "It knows no screen,", "no window and no file.")
    box(850, 60, 236, 92, BLUE, "replay program", "engine/src/bin/", "used by the checks only")
    box(850, 230, 236, 74, PINK, "checks", "check/, in Python")
    box(850, 398, 236, 74, DIM, "Neovim 0.11.5", "the judge", dashed=True)
    arrow("260,86 434,86", "keys, one at a time", at=(280, 78))
    arrow("440,126 266,126", "text, cursor, mode,", "and lines such as :w", at=(280, 146))
    arrow("142,158 142,244", "reads", "and saves", at=(152, 196), both=True)
    arrow("260,424 434,424", "keys", at=(280, 416))
    arrow("440,450 266,450", "text, cursor, mode", at=(280, 468))
    arrow("850,86 676,86", "keys", at=(730, 78))
    arrow("670,116 844,116", "the state", at=(714, 134))
    arrow("968,158 968,224", "the same text and keys,", "the state after them", at=(790, 184), both=True)
    arrow("968,310 968,392", "the same text and keys,", "the state after them", at=(790, 346), both=True)
    arrow("1086,267 1110,267 1110,26 142,26 142,54", "real keys on a pseudo-terminal, the screen and the saved bytes", at=(330, 18), both=True)
    save(name, 1130, 496, "".join(out))


with open(ROOT + "/WALKTHROUGH.md") as f: page = f.read()
for step in page.split("\n### ")[1:]:
    commands = keys = None
    for kind, block, picture in re.findall(r"^```(sh|keys)\n(.*?)\n```$|^!\[.*?\]\(docs/walkthrough/(.*?)\)$", step.split("\n## ")[0], re.M | re.S):
        if kind == "sh" and keys: keys += "\n$ " + block
        elif kind == "sh": commands = block
        elif kind == "keys": keys = keys + "\n" + block if keys else block
        elif ONLY not in picture: pass
        elif keys: session(picture, commands, keys)
        else: output(picture, shell(commands))
if ONLY in "01-architecture.svg": diagram("01-architecture.svg")
