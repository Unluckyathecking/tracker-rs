# Windows with no graphics driver, so the processor draws with DirectX 12.
export BUTTON="70 85" CLIP_SCALE=3 BEAT=1.5
powershell -Command "Set-DisplayResolution -Width 1920 -Height 1080 -Force" || true
run() { echo "== $*"; python3 "$@" || echo "exit $?"; }
for way in refuse burst; do run lab/lab/clicks.py work tell $way built/tell.exe; done
for turn in 1 2 3 4; do run lab/lab/clicks.py work tell-$turn play built/tell.exe; done
for turn in 1 2; do run lab/lab/clicks.py work tell-$turn jump built/tell.exe; done
