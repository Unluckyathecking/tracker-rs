"""A plain window with the menus that `drive.py` expects, to try the driving on.

    standin.py [late] [titled] [small] [welcome] [asks] [helpless]

It follows nothing: it answers with the known path, moved by as much as the click was
off. With `late` each answer is a frame behind, which the checks must notice.
The others put the version in the title, start in a small window, start with a dialog in
front that must be closed or that asks to go online, and leave out the last menu.
"""
import subprocess
import sys
import tkinter as tk
from pathlib import Path

import numpy as np
from PIL import Image, ImageTk

import clips

FONT = ("DejaVu Sans", 10)
MODES = set(sys.argv[1:])
LATE = "late" in MODES


class Window:
    def __init__(self):
        self.root = tk.Tk()
        self.root.title("Stand-in 0.0.0" if "titled" in MODES else "Stand-in")
        self.root.geometry("150x120+60+40" if "small" in MODES else "1100x760+60+40")
        self.root.option_add("*Font", FONT)
        self.rows, self.frames = [], []
        bar = tk.Menu(self.root)
        file, export, track, new, about, other = (tk.Menu(bar, tearoff=0) for _ in range(6))
        file.add_command(label="Open File...", command=lambda: self.ask(self.load))
        file.add_cascade(label="Export", menu=export)
        export.add_command(label="Data File...", command=self.save)
        track.add_cascade(label="New", menu=new)
        new.add_command(label="Point Mass")
        about.add_command(label="About Tracker...", command=lambda: self.dialog("Tracker 0.0.0"))
        for name, part in (("File", file), ("Edit", other), ("Video", other), ("Track", track), ("Help", about)):
            if name == "Help" and "helpless" in MODES:
                continue
            bar.add_cascade(label=name, menu=part)
        self.root.config(menu=bar)
        self.canvas = tk.Canvas(self.root, width=900, height=660)
        self.canvas.pack()
        self.canvas.bind("<Control-Shift-Button-1>", self.key)
        if "welcome" in MODES:
            self.greet("Welcome to the stand-in", "Close")
        if "asks" in MODES:
            self.greet("Look online for a newer version? ::error::shown safely", "Yes", "No")

    def greet(self, text, *buttons):
        """In front of the menus, which do nothing until it is closed."""
        window = self.dialog(text)
        window.title("Hello")
        window.geometry("+70+30")
        for name in buttons:
            tk.Button(window, text=name, command=window.destroy).pack()
        window.wait_visibility()
        window.grab_set()

    def dialog(self, text):
        window = tk.Toplevel(self.root)
        window.geometry("+300+620")
        tk.Label(window, text=text).pack(padx=30, pady=20)
        return window

    def ask(self, then):
        window = self.dialog("File Name")
        entry = tk.Entry(window, width=60)
        entry.pack()
        entry.focus_force()
        entry.bind("<Return>", lambda _: (then(Path(entry.get())), window.destroy()))

    def load(self, path):
        raw = subprocess.run(["ffmpeg", "-v", "error", "-i", str(path), "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], capture_output=True, check=True)
        self.name = path.stem
        self.frames = np.frombuffer(raw.stdout, np.uint8).reshape(-1, clips.HEIGHT, clips.WIDTH, 3)
        self.show(0)

    def show(self, n):
        self.picture = ImageTk.PhotoImage(Image.fromarray(self.frames[n]))
        self.canvas.create_image(40, 30, image=self.picture, anchor="nw")

    def key(self, event):
        x, y = clips.path(self.name, 0)
        self.off = event.x - 40 + 0.5 - x, event.y - 30 + 0.5 - y
        window = self.dialog("Autotracker")
        window.geometry("+960+300")
        tk.Button(window, text="Search", command=lambda: self.follow(0)).pack()

    def follow(self, n):
        x, y = clips.path(self.name, max(0, n - 1) if LATE else n)
        # Zero in the middle, and y upwards.
        self.rows.append((n / clips.RATE, x + self.off[0] - clips.WIDTH / 2, clips.HEIGHT / 2 - y - self.off[1]))
        self.show(n)
        if n + 1 < len(self.frames):
            self.root.after(15, self.follow, n + 1)

    def save(self):
        window = self.dialog("Export Data")
        tk.Radiobutton(window, text="Full Precision", value=1).pack()
        tk.Button(window, text="Save As...", command=lambda: self.ask(self.write)).pack()

    def write(self, path):
        path.write_text("t\tx\ty\n" + "".join("\t".join(map(repr, row)) + "\n" for row in self.rows))


Window().root.mainloop()
