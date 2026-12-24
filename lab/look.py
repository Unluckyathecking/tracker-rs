"""Open the sample in the packaged window as a person would, and keep pictures."""
import subprocess
import sys
import time

import hands
from PIL import ImageGrab

n = 0


def see(name):
    global n
    n += 1
    ImageGrab.grab().save(f"shots/{n:02}-{name}.png")


subprocess.Popen(sys.argv[1:])
time.sleep(8)
see("welcome")
hands.click(744, 508)
time.sleep(12)
see("sample")
# The menu, so that its places are known too.
hands.click(1338, 39)
time.sleep(1)
see("menu")
hands.key("esc")
time.sleep(1)
see("menu-closed")
