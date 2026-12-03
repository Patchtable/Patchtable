#!/usr/bin/env python3
"""Kleine Fernsteuerung für einen X11-Bildschirm (XTEST): Mausklicks, Ziehen und Tasten.

Wird von make-screenshots.sh benutzt, um Patchtable auf einem virtuellen Bildschirm (Xvfb) zu bedienen.
Benötigt das Python-Paket `python-xlib` (pip install python-xlib).

  xdrive.py click X Y            Linksklick
  xdrive.py rclick X Y           Rechtsklick
  xdrive.py move X Y             Maus bewegen
  xdrive.py drag X1 Y1 X2 Y2     ziehen (linke Taste)
  xdrive.py key space ctrl+comma Tasten (xdotool-Namen; + verbindet Tastenkombinationen)
  xdrive.py type "text"          Text tippen
  xdrive.py focus                Tastaturfokus auf das Patchtable-Fenster
  xdrive.py scroll X Y N         Mausrad (N > 0 hoch, N < 0 runter)
"""
import sys, time
from Xlib import X, XK, display
from Xlib.ext import xtest

d = display.Display()
root = d.screen().root


def sync(delay=0.08):
    d.sync()
    time.sleep(delay)


def move(x, y):
    xtest.fake_input(d, X.MotionNotify, x=int(x), y=int(y))
    sync(0.05)


def button(n, down):
    xtest.fake_input(d, X.ButtonPress if down else X.ButtonRelease, n)
    sync(0.04)


def click(x, y, n=1):
    move(x, y)
    time.sleep(0.05)
    button(n, True)
    button(n, False)
    sync(0.25)


def drag(x1, y1, x2, y2, steps=18):
    move(x1, y1)
    time.sleep(0.1)
    button(1, True)
    time.sleep(0.1)
    for i in range(1, steps + 1):
        move(x1 + (x2 - x1) * i / steps, y1 + (y2 - y1) * i / steps)
        time.sleep(0.03)
    time.sleep(0.1)
    button(1, False)
    sync(0.3)


ALIASES = {"ctrl": "Control_L", "shift": "Shift_L", "alt": "Alt_L", "return": "Return", "enter": "Return", "esc": "Escape",
           "escape": "Escape", "space": "space", "tab": "Tab", "comma": "comma", "period": "period", "plus": "plus",
           "minus": "minus", "delete": "Delete", "home": "Home", "question": "question"}


def keycode(name):
    sym = XK.string_to_keysym(ALIASES.get(name.lower(), name))
    if sym == 0:
        raise SystemExit(f"unbekannte Taste: {name}")
    code = d.keysym_to_keycode(sym)
    if not code:
        raise SystemExit(f"keine Taste für: {name}")
    return code


def key(combo):
    codes = [keycode(p) for p in combo.split("+")]
    for c in codes:
        xtest.fake_input(d, X.KeyPress, c)
        sync(0.03)
    for c in reversed(codes):
        xtest.fake_input(d, X.KeyRelease, c)
        sync(0.03)
    sync(0.25)


def type_text(text):
    for ch in text:
        name = {" ": "space", "-": "minus", ".": "period", ",": "comma"}.get(ch, ch)
        key(("shift+" + name.lower()) if ch.isupper() else name)


def focus():
    """Tastaturfokus auf das Patchtable-Fenster setzen (auf Xvfb ohne Fenstermanager nötig)."""
    def walk(w, depth=0):
        try:
            name = w.get_wm_name()
        except Exception:
            name = None
        if name and "Patchtable" in str(name):
            return w
        if depth < 3:
            try:
                for c in w.query_tree().children:
                    r = walk(c, depth + 1)
                    if r:
                        return r
            except Exception:
                pass
        return None
    w = walk(root)
    if w:
        w.set_input_focus(X.RevertToParent, X.CurrentTime)
        sync(0.2)
    return w is not None


def scroll(x, y, n):
    move(x, y)
    for _ in range(abs(int(n))):
        button(4 if n > 0 else 5, True)
        button(4 if n > 0 else 5, False)
    sync(0.3)


if __name__ == "__main__":
    a = sys.argv[1:]
    if not a:
        print(__doc__); raise SystemExit(2)
    cmd = a[0]
    if cmd == "click": click(a[1], a[2])
    elif cmd == "rclick": click(a[1], a[2], 3)
    elif cmd == "move": move(a[1], a[2])
    elif cmd == "drag": drag(*[float(v) for v in a[1:5]])
    elif cmd == "key":
        for k in a[1:]: key(k)
    elif cmd == "type": type_text(a[1])
    elif cmd == "focus": print("ok" if focus() else "Fenster nicht gefunden")
    elif cmd == "scroll": scroll(a[1], a[2], int(a[3]))
    else: raise SystemExit(__doc__)
