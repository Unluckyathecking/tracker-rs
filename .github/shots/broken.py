"""Break one rule at a time. Some test has to notice each."""
import re, subprocess, sys

sys.stdout = open("shots/broken.txt", "w")

T, M = "crates/app/src/tools/repeats/", "crates/app/src/model/"
RULES = [
    ("shared error shrinks", T + "average.rs", "scale: (mean * scale_error).abs(),", "scale: (mean * scale_error).abs() / n.sqrt(),"),
    ("shared error left out", T + "average.rs", "scale: (mean * scale_error).abs(),", "scale: 0.0 * scale_error,"),
    ("own errors ignored", T + "average.rs", "from_spread.max(from_runs)", "from_spread"),
    ("few runs not widened", T + "average.rs", " * small_sample_widening(count - 1)", " * small_sample_widening(1000)"),
    ("units mixed", T + "model.rs", "if !has_lengths || same {", "if !has_lengths || same || !same {"),
    ("left out still counts", T + "model.rs", "(!listed.run.left_out && listed.unlike.is_none())", "listed.unlike.is_none()"),
    ("nonsense accepted", T + "model.rs", "&& runs.earlier.iter().all(alike)", "&& (true || runs.earlier.iter().all(alike))"),
    ("long texts not cut", T + "model.rs", "const LONGEST: usize = 255;", "const LONGEST: usize = 9999;"),
    ("start not mentioned", T + "words.rs", 'name.contains("t = 0")', "name.is_empty()"),
    ("scale not confirmed", M + "session/another.rs", "scale: None,", "scale: setup.calibration.scale,"),
    ("size ignored", M + "session/another.rs", "size(&project.clip) == size(&setup.clip)", "size(&project.clip) != (0, 0) && size(&setup.clip) != (0, 0)"),
    ("rate ignored", M + "session/another.rs", ".abs() < 0.01", ".abs() < 99.0"),
    ("closes without asking", M + "session/another.rs", "next.saved = None;", ""),
    ("nothing asked", M + "session/another.rs", "next.carried = taken.question();", "next.carried = taken.question().filter(|_| false);"),
    ("part of the motion kept", M + "session/another.rs", "between: None,", "between: fit.between,"),
    ("still being followed", T + "model.rs", "if !session.is_settled() {", "if !session.is_settled() && false {"),
    ("lost not said", T + "model.rs", "let lost = session.lost();", "let lost = session.lost().filter(|_| false);"),
    ("wrong clip keeps what it dropped", M + "session/another.rs", "self.began.as_deref().cloned()", "self.began.as_deref().cloned().filter(|_| false)"),
    ("drawn line lost", M + "session/another.rs", "_ => self.draft,", "_ => None,"),
    ("project taken over", M + "desk.rs", "Some(next) if opened.file.is_none() =>", "Some(next) =>"),
    ("any clip takes over", M + "desk.rs", "    pub fn open_file(&mut self, path: PathBuf) {\n        self.another = None;", "    pub fn open_file(&mut self, path: PathBuf) {"),
    ("sample takes over", M + "desk.rs", "    pub fn open_sample(&mut self) {\n        self.another = None;", "    pub fn open_sample(&mut self) {"),
]
missed = 0
for name, path, old, new in RULES:
    text = open(path).read()
    if text.count(old) != 1:
        print("BAD RULE", name); missed += 1; continue
    open(path, "w").write(text.replace(old, new))
    done = subprocess.run(["cargo", "test", "--locked", "-p", "tracker-app", "--lib", "--", "repeats", "another"], capture_output=True, text=True)
    open(path, "w").write(text)
    failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", done.stdout, re.M)))
    if not failed:
        missed += 1
        print("NOT NOTICED", name, done.stderr[-1500:])
    else:
        print("noticed:", name, "by", ", ".join(f.split("::")[-1] for f in failed))
    sys.stdout.flush()
sys.exit(missed > 0)
