"""The mouse, the keyboard and the screen, on Linux and Windows."""

import ctypes
import os
import subprocess
import time

import mss

WINDOWS = os.name == "nt"

if WINDOWS:
    user = ctypes.windll.user32
    user.SetProcessDPIAware()
    KEYS = {"space": 0x20, "Next": 0x22, "Right": 0x27, "End": 0x23, "Home": 0x24, "s": 0x53, "ctrl": 0x11}

    def move(x, y):
        user.SetCursorPos(int(x), int(y))

    def press(down):
        user.mouse_event(2 if down else 4, 0, 0, 0, 0)

    def key(name, ctrl=False):
        codes = [KEYS["ctrl"]] * ctrl + [KEYS[name]]
        for code in codes:
            user.keybd_event(code, 0, 0, 0)
        for code in reversed(codes):
            user.keybd_event(code, 0, 2, 0)

else:
    X = ctypes.CDLL("libX11.so.6")
    TEST = ctypes.CDLL("libXtst.so.6")
    X.XOpenDisplay.restype = ctypes.c_void_p
    X.XStringToKeysym.restype = ctypes.c_ulong
    X.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
    X.XFlush.argtypes = [ctypes.c_void_p]
    TEST.XTestFakeMotionEvent.argtypes = [ctypes.c_void_p] + [ctypes.c_int] * 3 + [ctypes.c_ulong]
    TEST.XTestFakeButtonEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
    TEST.XTestFakeKeyEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
    display = X.XOpenDisplay(None)

    def move(x, y):
        TEST.XTestFakeMotionEvent(display, -1, int(x), int(y), 0)
        X.XFlush(display)

    def press(down):
        TEST.XTestFakeButtonEvent(display, 1, int(down), 0)
        X.XFlush(display)

    def key(name, ctrl=False):
        names = ["Control_L"] * ctrl + [name]
        codes = [X.XKeysymToKeycode(display, X.XStringToKeysym(n.encode())) for n in names]
        for code in codes:
            TEST.XTestFakeKeyEvent(display, code, 1, 0)
        for code in reversed(codes):
            TEST.XTestFakeKeyEvent(display, code, 0, 0)
        X.XFlush(display)


camera = mss.mss()


def width():
    return camera.monitors[1]["width"]


def fill():
    """Make the program's window as large as the screen."""
    if WINDOWS:
        user.ShowWindow(user.FindWindowW(None, "Open Physics Tracker"), 3)
        if os.environ.get("FRONT") == "old":
            return
        time.sleep(0.5)
        # Windows gives the keys to a window once its title has been clicked.
        click(width() // 2, 10)
    else:
        subprocess.run(["wmctrl", "-r", ":ACTIVE:", "-b", "add,maximized_vert,maximized_horz"], check=True)


def grab(area=None):
    """The screen, or a part of it given as left, top, width and height."""
    if area is None:
        return camera.grab(camera.monitors[0])
    left, top, width, height = map(int, area)
    return camera.grab({"left": left, "top": top, "width": width, "height": height})


def save(path):
    from PIL import Image

    shot = grab()
    Image.frombytes("RGB", shot.size, shot.bgra, "raw", "BGRX").save(path)


def click(x, y):
    move(x, y)
    press(True)
    press(False)


def clear():
    """The runner's own terminal would cover the program."""
    if WINDOWS:
        user.ShowWindow(user.FindWindowW("CASCADIA_HOSTING_WINDOW_CLASS", None), 6)


def start(command, log):
    if os.environ.get("FRONT") != "old":
        clear()
    return subprocess.Popen(command, stdout=log, stderr=log)


def wait(what, until, seconds=60):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        found = until()
        if found is not None:
            return found
        time.sleep(0.05)
    save(f"work/lost-{int(time.time())}.png")
    raise SystemExit(f"waited in vain for {what}")
