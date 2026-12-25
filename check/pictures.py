"""Draws the terminal program as SVG files, for whoever cannot sit in front of it: make pictures. The colours are the ones it sends. In a
ph pane the shader of ph turns the two neon colours and adds the light, which is not in these pictures."""
import html, os, shutil, unicodedata
import tui

OUT = tui.ROOT + "/tmp/pictures"
W, H, SIZE = 9, 20, 15  # a cell and its letters, in pixels
SCENES = {"normal": "jjjjww", "insert": "jjjjwwiidx, <Esc>:<Esc>i", "visual": "9jvjj2w", "lines": "14jVjjj", "block": "15jw<C-v>jjj$", "command": "x:%s/hello/goodbye/", "error": "xqa:nope<CR>"}


def cells(term):
    """The screen as SVG elements, its first cell at 0, 0."""
    colour = lambda c, other: "#%02x%02x%02x" % c if c else other
    out = []
    for y, row in enumerate(term.cells):
        for x, (c, (letters, ground, bold, rev)) in enumerate(row):
            fg, bg = colour(letters, "#d0d0d0"), colour(ground, "#0c0c10")
            if rev: fg, bg = bg, fg
            at_cursor = (x, y) == (term.x, term.y)
            if at_cursor and term.shape == 2: fg, bg = "#0c0c10", "#e6e6e6"
            wide = 1 + (c != "" and unicodedata.east_asian_width(c[0]) in "WF")
            if c and bg != "#0c0c10": out.append('<rect x="%d" y="%d" width="%d" height="%d" fill="%s"/>' % (x * W, y * H, W * wide, H, bg))
            if at_cursor and term.shape != 2: out.append('<rect x="%d" y="%d" width="%d" height="%d" fill="#e6e6e6"/>' % ((x * W, y * H, 2, H) if term.shape == 6 else (x * W, y * H + H - 2, W, 2)))
            if c.strip(): out.append('<text x="%d" y="%d" fill="%s"%s>%s</text>' % (x * W, y * H + 15, fg, ' font-weight="bold"' if bold else "", html.escape(c)))
    return "".join(out)


def svg(term):
    w, h = term.w * W, term.h * H
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="-12 -12 %d %d" width="%d" height="%d" font-family="Menlo, monospace" font-size="%d" shape-rendering="crispEdges">'
            '<rect x="-12" y="-12" width="100%%" height="100%%" fill="#0c0c10"/>%s</svg>\n') % (w + 24, h + 24, w + 24, h + 24, SIZE, cells(term))


if __name__ == "__main__":
    os.makedirs(tui.DIR, exist_ok=True); os.makedirs(OUT, exist_ok=True)
    for look, env in (("own", {}), ("pane", {"PH_PANE": "1"})):
        for scene, keys in SCENES.items():
            shutil.copy(tui.ROOT + "/tui/sample.txt", tui.DIR + "/sample.txt")
            m = tui.Modal("sample.txt", size=(96, 28), env=env); m.ready(); m.type(keys); m.settle()
            with open("%s/%s-%s.svg" % (OUT, look, scene), "w") as f: f.write(svg(m.term))
            print("%s/%s-%s.svg" % (OUT, look, scene))
            m.p.kill(); m.end()
    shutil.rmtree(tui.DIR)
