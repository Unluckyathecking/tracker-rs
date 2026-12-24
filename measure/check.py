"""Rows with a known link, to see what links.py makes of them."""

import numpy as np

rng = np.random.default_rng(0)
FRAMES = 120
for link in (0.0, 0.3, 0.45, 0.8, 0.95):
    for path in ("throw", "swing"):
        for clip in range(16):
            error = rng.normal(0, 0.05, (FRAMES, 2))
            for t in range(1, FRAMES):
                error[t] = link * error[t - 1] + (1 - link**2) ** 0.5 * error[t]
            error += rng.normal(0, 0.3, 2)
            error[0] = 0
            for t in range(FRAMES):
                x, y = 3 * t, 400 - 6 * t + 0.05 * t * t
                if path == "swing":
                    # Once to and fro in 40 frames.
                    x = 300 + 100 * np.sin(2 * np.pi * t / 40)
                px, py = error[t] + (x, y)
                print(f"known link {link} {path},{clip},{t},{px:.5f},{py:.5f},{x:.5f},{y:.5f},0.05,0.05")
