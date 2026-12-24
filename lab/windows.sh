# Windows with no graphics driver, so the processor draws with DirectX 12.
export BUTTON="70 85" CLIP_SCALE=3 BEAT=1.5
powershell -Command "Set-DisplayResolution -Width 1920 -Height 1080 -Force" || true
powershell -Command "Get-CimInstance Win32_Processor | Select Name,NumberOfLogicalProcessors | Format-List"
run() { echo "== $*"; python3 "$@" || echo "exit $?"; }
run lab/lab/box.py old built/old.exe
run lab/lab/box.py new built/960.exe
# Watched and not, large and small, in turn.
for turn in 1 2 3; do
  for kind in 2048 2048-blind 960 960-blind; do
    run lab/lab/clicks.py work $kind-$turn rate built/$kind.exe
  done
done
run lab/lab/delay.py work delay built/delay.exe
export GAPS="3 2.5 2 1.5 1 0.5"
run lab/lab/clicks.py work 960 gaps built/960.exe
run lab/lab/clicks.py work 960 refuse built/960.exe
for kind in 960 960-blind; do
  for way in play jump quick; do
    run lab/lab/clicks.py work $kind $way built/$kind.exe
  done
done
