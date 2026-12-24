"""patch.py HOW WORKTREE: change the program for a measurement.

`delay` prints when each frame has been drawn. `tell` prints every press that is heard
of and what became of it. `blind` takes every picture to be on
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


SIGHT = "crates/app/src/ui/sight.rs"
if how == "delay":
    change(SIGHT, "        let drawn = Arc::clone(&self.drawn);\n", "        let drawn = Arc::clone(&self.drawn);\n        let told = self.sent.map_or(0, |sent| sent.frame);\n")
    change(
        SIGHT,
        "*drawn = Some((awaited, Instant::now()));",
        "*drawn = Some((awaited, Instant::now()));\n"
        "let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);\n"
        'eprintln!("drawn {told} {}", now.unwrap().as_secs_f64());',
    )
elif how.isdigit():
    change("crates/app/src/ui/screen.rs", "const SMALL: usize = 960;", f"const SMALL: usize = {how};")
elif how == "latency":
    change(
        "crates/app/src/main.rs",
        "        ..Default::default()\n    }\n}",
        "        wgpu_options: eframe::egui_wgpu::WgpuConfiguration {\n"
        "            surface: eframe::egui_wgpu::SurfaceConfig::LOW_LATENCY,\n"
        "            ..Default::default()\n        },\n"
        "        ..Default::default()\n    }\n}",
    )
elif how == "tell":
    change(SIGHT, "    nth: u64,\n", "    pub nth: u64,\n")
    change(
        SIGHT,
        "                self.press = Some(Press {\n",
        '                eprintln!("down {} at {} {} on {:?} inside {is_inside}", act.nth, pos.x, pos.y, act.on.map(|s| s.frame));\n'
        "                self.press = Some(Press {\n",
    )
    change(SIGHT, "        acts.insert(act.nth);\n", '        acts.insert(act.nth);\n        eprintln!("refused {} {why:?}", act.nth);\n')
    change(
        SIGHT,
        "        refused.said.get_or_insert(self.pass);\n",
        "        if refused.said.is_none() {\n"
        '            eprintln!("said {}", refused.acts.iter().map(u64::to_string).collect::<Vec<_>>().join(" "));\n'
        "        }\n"
        "        refused.said.get_or_insert(self.pass);\n",
    )
    change(
        "crates/app/src/ui/video.rs",
        "        session.click(on.frame, at);",
        '        eprintln!("used {} for {}", act.nth, on.frame);\n        session.click(on.frame, at);',
    )
elif how == "certain":
    # As before: whatever was sent last is taken to be what the person sees.
    change("crates/app/src/ui/sight.rs", "self.seen = self.sent.filter(|_| self.arrived);", "self.seen = self.sent;")
elif how == "blind":
    change("crates/app/src/ui/mod.rs", "self.when_drawn = Some(when_drawn);", "let _ = when_drawn;")
