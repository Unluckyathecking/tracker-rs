"""Can a repeated picture be told from rest by the track alone: still for one step, then on the same way? Made-up clips only."""
import sys, os, json, tempfile, subprocess, zlib, itertools
from multiprocessing import Pool
import numpy as np
W, H, N = 640, 360, 150
SEED = sys.argv[1] if len(sys.argv) > 1 else "note-1"

def blur(a, k):
    for ax in (0, 1):
        for _ in range(k): a = (np.roll(a, 1, ax) + 2 * a + np.roll(a, -1, ax)) / 4
    return a

def path(kind, rng):
    """True place at every camera tick, two more than N for dropped ones."""
    t = np.arange(N + 40) / 30.
    x, y = np.full(len(t), 320.), np.full(len(t), 180.)
    if kind == "swing": x = 320 + 180 * np.sin(2 * np.pi * t / 1.7 + rng.uniform(0, 6)); y = 200 - 40 * ((x - 320) / 180)**2
    if kind == "slow swing": x = 320 + 25 * np.sin(2 * np.pi * t / 2.1 + rng.uniform(0, 6))
    if kind == "bounce":
        # sides and floor, timed so that some steps come out as nearly nothing
        u = (t * rng.uniform(170, 260) + rng.uniform(0, 400)) % 800; x = 120 + np.where(u < 400, u, 800 - u)
    if kind == "circle": w = rng.uniform(2, 7); x = 320 + 120 * np.cos(w * t); y = 180 + 120 * np.sin(w * t)
    if kind == "throw":
        u = t % 1.2; x = 100 + 330 * abs(t % 2.4 - 1.2); y = 330 - 560 * u + 0.5 * 930 * u * u
    if kind == "up and down":
        u = t % 1.2; y = 330 - 560 * u + 0.5 * 930 * u * u
    if kind in ("stop and go", "one-frame stops"):
        v = np.zeros(len(t)); k = 0
        while k < len(t):
            a, b = rng.integers(8, 20), (1 if kind == "one-frame stops" else rng.integers(3, 12)); v[k:k + a] = rng.uniform(2, 7) * rng.choice([-1, 1]); k += a + b
        x = 320 + np.cumsum(v); x = 120 + np.abs((x - 120) % 800 - 400)
    return x, y

PATTERNS = ("none 1", "none 2", "none 3", "none 4", "none 5", "series", "every fifth")

def ticks(pattern, rng):
    """The moment each picture shows, in camera ticks, and which pictures are repeats."""
    if pattern == "every fifth": k = np.arange(N); return np.floor(k * .8), k % 5 == 1
    if pattern.startswith("none"): return np.arange(N, dtype=float), np.zeros(N, bool)
    if pattern.startswith("series"):
        t, rep = np.arange(N, dtype=float), np.zeros(N, bool); k = int(rng.integers(20, 60))
        for _ in range(int(rng.integers(4, 15))): t[k] = k - 1; rep[k] = True; k += int(rng.integers(2, 6))
        return t, rep
    if pattern == "every picture twice": k = np.arange(N); return (k // 2) * 2., k % 2 == 1
    t, rep = np.arange(N, dtype=float), np.zeros(N, bool)
    for k in np.sort(rng.choice(np.arange(10, N - 10, 8), 8, replace=False)):
        if pattern == "double step": t[k] = k - 1; rep[k] = True
        if pattern == "caught up over 3": t[k:k + 3] = k - 1 + np.array([0, 4 / 3, 8 / 3]); rep[k] = True
        if pattern == "two in a row": t[k:k + 2] = k - 1; rep[k:k + 2] = True
    return t, rep

def clip(kind, noise, denoise, shake, pattern, rng):
    """Pictures as the recorder hands them to the encoder, where the ball is, and which are repeats."""
    x, y = path(kind, rng)
    ground = 110 + 60 * blur(rng.normal(size=(H + 40, W + 40)), 6) * 6 + 12 * rng.normal(size=(H + 40, W + 40)) * 0.5
    ground = np.clip(blur(ground, 1), 30, 220); yy, xx = np.mgrid[0:H, 0:W]
    wob = np.cumsum(rng.normal(0, shake, (N + 40, 2)), 0) if shake else np.zeros((N + 40, 2))
    wob = wob - np.array([np.convolve(wob[:, i], np.ones(25) / 25, "same") for i in (0, 1)]).T
    shows, rep = ticks(pattern, rng); all_ticks = np.arange(N + 40)
    at = lambda v, t: np.interp(t, all_ticks, v)
    frames, places, smooth, last = [], [], None, None
    for k in range(N):
        if rep[k]: frames.append(last); places.append(places[-1]); continue
        t = shows[k]; dx, dy = at(wob[:, 0], t), at(wob[:, 1], t); i, j = int(np.floor(dx)), int(np.floor(dy)); fx, fy = dx - i, dy - j
        g = ground[20 + j:21 + j + H, 20 + i:21 + i + W]
        g = (g[:-1, :-1] * (1 - fx) + g[:-1, 1:] * fx) * (1 - fy) + (g[1:, :-1] * (1 - fx) + g[1:, 1:] * fx) * fy
        px, py = at(x, t) - dx, at(y, t) - dy
        cover = np.clip(13.5 - np.hypot(xx - px, yy - py), 0, 1); pic = g * (1 - cover) + 225 * cover
        pic = pic + rng.normal(0, noise, pic.shape) * np.sqrt(pic / 128)
        if denoise:
            if smooth is not None:
                keep = denoise * np.exp(-(blur(pic - smooth, 2) / (2 * noise + 1))**2); pic = keep * smooth + (1 - keep) * pic
            smooth = pic
        last = np.clip(np.round(pic), 0, 255).astype(np.uint8); frames.append(last); places.append((px, py))
    return np.array(frames), np.array(places), rep

def follow(frames, places, coder):
    """The notes that the program itself gives."""
    with tempfile.TemporaryDirectory() as d:
        subprocess.run(["ffmpeg", "-v", "error", "-f", "rawvideo", "-pix_fmt", "gray", "-s", f"{W}x{H}", "-r", "30", "-i", "-", "-pix_fmt", "yuv420p", *CODERS[coder], "-threads", "1", f"{d}/c.mp4"], input=frames.tobytes(), check=True)
        x, y = places[0]
        out = subprocess.run([PROGRAM, "track", f"{d}/c.mp4", "--at", f"{x:.1f},{y:.1f}", "--radius", "13", "--project", f"{d}/p.motion"], capture_output=True, text=True)
        try: n = len(json.load(open(f"{d}/p.motion"))["objects"][0]["marks"])
        except FileNotFoundError: return 0, False, out.stderr[-200:]
        text = out.stdout + out.stderr
        return n, "repeats pictures" in text, next((l for l in text.splitlines() if "repeats pictures" in l), "")

CODERS = {"x264 23": ["-c:v", "libx264", "-crf", "23"], "x264 30": ["-c:v", "libx264", "-crf", "30"], "phone": ["-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency", "-b:v", "6M", "-g", "30"], "x265 28": ["-c:v", "libx265", "-crf", "28", "-x265-params", "log-level=none"]}
PROGRAM = os.path.abspath("target/release/opt-track")

def run(job):
    kind, (noise, denoise, coder), shake, pattern = job
    rng = np.random.default_rng(zlib.crc32(repr((SEED, job)).encode()))
    frames, places, rep = clip(kind, noise, denoise, shake, pattern, rng)
    return job, follow(frames, places, coder)

KINDS = ("swing", "slow swing", "bounce", "circle", "throw", "up and down", "stop and go", "one-frame stops", "rest")
def jobs():
    pics = ((1., 0, "x264 23"), (2.5, .7, "x264 30"), (2.5, 0, "phone"), (5., .7, "x265 28"))
    return [j for j in itertools.product(KINDS, pics, (0, .3), PATTERNS)]

if __name__ == "__main__":
    with Pool() as pool: done = pool.map(run, jobs(), chunksize=2)
    for name in ("none", "series", "every fifth"):
        for kind in KINDS:
            rows = [r for j, r in done if j[3].startswith(name) and j[0] == kind]; full = [r for r in rows if r[0] > N / 2]
            print(f"RESULT {name}, {kind}: noted {sum(r[1] for r in rows)} of {len(rows)}, of those followed for over half {sum(r[1] for r in full)} of {len(full)}")
    for j, r in done:
        if j[3].startswith("none") and r[1] and j[0] != "one-frame stops": print("RESULT wrong", j, r)
