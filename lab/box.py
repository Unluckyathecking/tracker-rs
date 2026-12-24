"""Does the program say so when no graphics can be started?

box.py NAME COMMAND...

It is started as from Explorer, with nowhere to write to. OpenGL fails by itself on
this machine. WGPU_BACKEND names graphics that the program is not built with, so
DirectX fails too.
"""

import os
import subprocess
import sys
import time

import desk

name, *command = sys.argv[1:]
desk.clear()
program = subprocess.Popen(
    command,
    env={**os.environ, "WGPU_BACKEND": "vulkan"},
    creationflags=subprocess.DETACHED_PROCESS,
    close_fds=True,
)
time.sleep(15)
box = desk.user.FindWindowW("#32770", "Open Physics Tracker")
running = program.poll() is None
desk.save(f"work/{name}-box.png")
print(f"RESULT {name}: {'a box' if box else 'no box'}, {'still open' if running else f'ended with {program.returncode}'}")
if box:
    desk.user.PostMessageW(box, 0x0010, 0, 0)  # Close it.
    print(f"RESULT {name}: then ended with {program.wait(20)}")
elif running:
    program.kill()
