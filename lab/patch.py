"""patch.py HOW WORKTREE: change the program for a measurement.

`delay` prints when each frame has been drawn. `blind` takes every picture to be on
the screen at once, as the program did before.
"""

import sys
from pathlib import Path

how, tree = sys.argv[1:]


def change(path, old, new):
    path = Path(tree, path)
    text = path.read_text()
    assert text.count(old) == 1, (path, old)
    path.write_text(text.replace(old, new))


if how == "delay":
    change(
        "crates/app/src/ui/sight.rs",
        "*drawn = Some((sent.pass, Instant::now()));",
        "*drawn = Some((sent.pass, Instant::now()));\n"
        "let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);\n"
        'eprintln!("drawn {} {}", sent.frame, now.unwrap().as_secs_f64());',
    )
elif how.isdigit():
    change("crates/app/src/ui/screen.rs", "const SMALL: usize = 960;", f"const SMALL: usize = {how};")
elif how == "certain":
    # As before: whatever was sent last is taken to be what the person sees.
    change("crates/app/src/ui/sight.rs", "self.seen = self.sent.filter(|_| self.arrived);", "self.seen = self.sent;")
elif how == "blind":
    change("crates/app/src/ui/mod.rs", "self.when_drawn = Some(when_drawn);", "let _ = when_drawn;")
