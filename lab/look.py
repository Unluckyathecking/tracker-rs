"""First look: open the welcome screen, then the sample, and keep pictures."""
import subprocess
import sys
import time

import hands
from PIL import ImageGrab

command = sys.argv[1:]
n = 0


def see(name):
    global n
    n += 1
    ImageGrab.grab().save(f"shots/{n:02}-{name}.png")


subprocess.Popen(command)
time.sleep(8)
see("welcome")
hands.key("tab")
time.sleep(1)
see("tab-1")
hands.key("tab")
time.sleep(1)
see("tab-2")
hands.key("enter")
time.sleep(12)
see("after-enter")
