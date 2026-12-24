# Windows with no graphics driver, so the processor draws with DirectX 12.
export BUTTON="70 85" CLIP_SCALE=3
powershell -Command "Set-DisplayResolution -Width 1920 -Height 1080 -Force" || true
run() { echo "== $*"; python3 "$@" || echo "exit $?"; }
for kind in blind full 1280 960 640; do
  run lab/lab/clicks.py work $kind rate built/$kind.exe
done
for kind in blind 960; do
  for way in quick play jump pace gaps; do
    run lab/lab/clicks.py work $kind $way built/$kind.exe
  done
done
run lab/lab/delay.py work delay built/delay.exe
