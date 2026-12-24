"""Mouse and keys, sent to the system as if by a person."""
import subprocess
import sys
import time

if sys.platform == "linux":
    def _x(*words):
        subprocess.run(["xdotool", *map(str, words)], check=True)

    def move(x, y):
        _x("mousemove", x, y)

    def button(down):
        _x("mousedown" if down else "mouseup", 1)

    def text(words):
        _x("type", "--delay", 40, words)

    def key(name, *held):
        names = {"enter": "Return", "tab": "Tab", "esc": "Escape"}
        _x("key", "+".join([*("ctrl" if h == "main" else h for h in held), names.get(name, name)]))
else:
    from pynput.keyboard import Controller, Key
    from pynput.mouse import Button
    from pynput.mouse import Controller as Mouse

    keys, mouse = Controller(), Mouse()
    MAIN = Key.cmd if sys.platform == "darwin" else Key.ctrl

    def move(x, y):
        mouse.position = (x, y)

    def button(down):
        (mouse.press if down else mouse.release)(Button.left)

    def text(words):
        for one in words:
            keys.type(one)
            time.sleep(0.04)

    def key(name, *held):
        named = {"enter": Key.enter, "tab": Key.tab, "esc": Key.esc}.get(name, name)
        held = [MAIN if h == "main" else Key.shift for h in held]
        for one in held:
            keys.press(one)
        time.sleep(0.05)
        keys.press(named)
        time.sleep(0.05)
        keys.release(named)
        for one in reversed(held):
            keys.release(one)


def click(x, y):
    move(x, y)
    time.sleep(0.4)
    button(True)
    time.sleep(0.1)
    button(False)
    time.sleep(0.6)


def drag(a, b):
    move(*a)
    time.sleep(0.4)
    button(True)
    for k in range(1, 21):
        move(a[0] + (b[0] - a[0]) * k / 20, a[1] + (b[1] - a[1]) * k / 20)
        time.sleep(0.03)
    time.sleep(0.2)
    button(False)
    time.sleep(0.6)
