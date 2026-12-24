# Windows with no graphics driver, so the processor draws with DirectX 12.
export BUTTON="70 85" CLIP_SCALE=3 BEAT=1.5
powershell -Command "Set-DisplayResolution -Width 1920 -Height 1080 -Force" || true
powershell -Command "Get-CimInstance Win32_Processor | Select Name,NumberOfLogicalProcessors | Format-List"
run() { echo "== $*"; python3 "$@" || echo "exit $?"; }
# Does it matter how the window was brought to the front?
for turn in 1 2; do
  FRONT=old run lab/lab/clicks.py work 960-blind-old-$turn rate built/960-blind.exe
  run lab/lab/clicks.py work 960-blind-new-$turn rate built/960-blind.exe
done
# Watched and not, large and small, in turn.
for turn in 1 2 3; do
  for kind in 960 960-blind 960-latency 2048 2048-blind; do
    run lab/lab/clicks.py work $kind-$turn rate built/$kind.exe
  done
done
run lab/lab/delay.py work delay-1 built/delay.exe
run lab/lab/delay.py work delay-2 built/delay.exe
for way in refuse burst; do run lab/lab/clicks.py work tell $way built/tell.exe; done
for turn in 1 2 3; do run lab/lab/clicks.py work tell-$turn play built/tell.exe; done
run lab/lab/clicks.py work tell jump built/tell.exe
