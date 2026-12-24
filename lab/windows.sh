# Windows with no graphics driver, so the processor draws with DirectX 12.
export BUTTON="70 85" CLIP_SCALE=3 BEAT=1.5 SAYS_SLOW=1
powershell -Command "Set-DisplayResolution -Width 1920 -Height 1080 -Force" || true
run() { echo "== $*"; python3 "$@" || echo "exit $?"; }
# With the sentence for slow computers. The counting is done.
run lab/lab/clicks.py work tell refuse built/tell.exe
run lab/lab/clicks.py work tell burst built/tell.exe
