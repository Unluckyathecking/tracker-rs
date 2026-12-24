"""Start a program that opens our magenta clip, and wait until the screen shows it.

seen.py PICTURE COMMAND...   saves the last look at the screen as PICTURE
"""

import subprocess
import sys
import time

from PIL import ImageGrab


def share(screen):
    """How much of the screen is magenta, from 0 to 1."""
    data = screen.convert("RGB").resize((320, 200)).tobytes()
    pixels = list(zip(data[::3], data[1::3], data[2::3]))
    return sum(r > 180 and g < 90 and b > 180 for r, g, b in pixels) / len(pixels)


picture, *command = sys.argv[1:]
if share(ImageGrab.grab()) > 0.01:
    sys.exit("The screen is magenta before the program starts")
# Windows does not pass these on by itself.
subprocess.Popen(command, stdout=sys.stdout, stderr=sys.stderr)
for _ in range(60):
    time.sleep(1)
    screen = ImageGrab.grab()
    if share(screen) > 0.05:
        break
screen.save(picture)
print(f"{share(screen):.0%} of the screen shows the clip")
sys.exit(share(screen) <= 0.05)
