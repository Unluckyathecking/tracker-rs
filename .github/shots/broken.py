"""Break one rule at a time. Some test has to notice each."""
import re, subprocess, sys

# Both in the log and in a file, line by line, so that a stop still leaves what was done.
record = open("shots/broken.txt", "w")

def tell(*words):
    print(*words, flush=True)
    print(*words, file=record, flush=True)

T, M = "crates/app/src/tools/repeats/", "crates/app/src/model/"
RULES = [
    ("shared error shrinks", T + "average.rs", "scale: (mean * scale_error).abs(),", "scale: (mean * scale_error).abs() / n.sqrt(),"),
    ("shared error left out", T + "average.rs", "scale: (mean * scale_error).abs(),", "scale: 0.0 * scale_error,"),
    ("own errors ignored", T + "average.rs", "from_spread.max(from_runs)", "from_spread"),
    ("few runs not widened", T + "average.rs", " * small_sample_widening(count - 1)", " * small_sample_widening(1000)"),
    ("units mixed", T + "model.rs", "(unit != real)", "(unit != real && unit.is_empty())"),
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
    ("lost not said", T + "model.rs", "(session.lost(), session.zero_moved())", "(session.lost().filter(|_| false), session.zero_moved())"),
    ("wrong clip keeps what it dropped", M + "session/another.rs", "self.began.as_deref().cloned()", "self.began.as_deref().cloned().filter(|_| false)"),
    ("drawn line lost", M + "session/another.rs", "_ => self.draft,", "_ => None,"),
    ("project taken over", M + "desk.rs", "if opened.file.is_none() && opened.recovered.is_none()", "if opened.recovered.is_none()"),
    ("any clip takes over", M + "desk.rs", "    pub fn open_file(&mut self, path: PathBuf) {\n        self.another = None;", "    pub fn open_file(&mut self, path: PathBuf) {"),
    ("sample takes over", M + "desk.rs", "    pub fn open_sample(&mut self) {\n        self.another = None;", "    pub fn open_sample(&mut self) {"),
    ("axes not mentioned with a line", M + "session/another.rs", "let hint = if self.moved_axes {", "let hint = if self.moved_axes && false {"),
    ("axes not mentioned without one", M + "session/another.rs", "(true, true) => KEPT_AXES,\n            (true, false)", "(true, _)"),
    ("axes alone not asked about", M + "session/another.rs", "None if !self.moved_axes => return None,", "None if self.same_size || !self.moved_axes => return None,"),
    ("axes hidden by slow motion", M + "session/another.rs", "(true, true) => KEPT_AXES,\n            (false, true)", "(true, true) => \"The filming speed is from the last clip.\",\n            (false, true)"),
    ("warnings of runs not named", T + "words.rs", "own_warnings(list).into_iter().collect()", "own_warnings(list).into_iter().filter(|_| false).collect()"),
    ("run left out is named", T + "words.rs", "let warned = counted\n        .iter()", "let all: Vec<usize> = (0..list.len()).collect();\n    let warned = all\n        .iter()"),
    ("one run warned of as an average", T + "words.rs", "_ if counted.len() < 2 => return None,", ""),
    ("closing says it is a run", M + "desk.rs", "matches!(self.leaving, Some(Leaving::Open(_)))", "self.leaving.is_some()"),
    ("saved run said to be lost", M + "desk.rs", "is_open && !has_file", "is_open && (has_file || !has_file)"),
    ("wrong clip said to be a run", M + "session/another.rs", "if self.is_instead {", "if self.is_instead && false {"),
    ("long question pushes the button out", "crates/app/src/ui/prompt.rs", "LENGTH_ROOM: f32 = 310.0", "LENGTH_ROOM: f32 = 0.0"),
    ("dialog does not say it", "crates/app/src/ui/dialogs.rs", "desk.leaves_behind().map_or_else", "desk.leaves_behind().filter(|_| false).map_or_else"),
    ("axes forgotten with a new line", M + "session/length.rs", "self.drew_own_line();", "self.carried = None;"),
    ("recovered work taken over", M + "desk.rs", "if opened.file.is_none() && opened.recovered.is_none()", "if opened.file.is_none()"),
    ("next clip taken for a save", M + "desk.rs", "Self::AskWhereToSaveCopy | Self::AskWhereToPutTable => true,\n            Self::AskWhatToOpen | Self::AskForVideo | Self::AskForAnother", "Self::AskWhereToSaveCopy | Self::AskWhereToPutTable | Self::AskForAnother => true,\n            Self::AskWhatToOpen | Self::AskForVideo"),
    ("marks kept without their line", M + "session/another.rs", "marks_between: Vec::new(),", ""),
    ("ruler marks not refused", T + "model.rs", "scale_error.is_infinite()", "scale_error.is_nan()"),
    ("average of misses has a range", T + "model.rs", "doubts: runs.iter().flat_map(|run| run.doubts.clone()).collect(),", "doubts: Vec::new(),"),
    ("range of misses taken apart", T + "words.rs", "if !is_known(list) {\n        return Vec::new();\n    }\n    let count =", "let count ="),
    ("doubts said without a range", T + "words.rs", "if !is_known(list) {\n        return Vec::new();\n    }\n    let counted =", "let counted ="),
    ("doubts of a run dropped", T + "model.rs", "doubts: fit.doubts.clone(),", "doubts: fit.doubts.iter().copied().filter(|doubt| doubt.is_warning()).collect(),"),
    ("one bad run hides the rest", T + "model.rs", "counted(list).iter().all(|&k| !list[k].run.misses())", "list.iter().all(|listed| !listed.run.misses())"),
    ("earlier unit said to be changeable", T + "model.rs", "let what = if !is_open {", "let what = if !is_open && false {"),
    ("run left out chooses the unit", T + "model.rs", "runs.iter().filter(|run| !run.left_out);", "runs.iter();"),
    ("luck taken for a wide range", T + "words.rs", "let so = if average.is_from_runs {", "let so = if average.is_from_runs && false {"),
    ("wrong shape not mentioned", T + "words.rs", "if !notes.is_empty() {", "if !notes.is_empty() && false {"),
    ("linked points not mentioned", T + "words.rs", "let all = [Doubt::Linked, Doubt::TooShort];", "let all = [Doubt::TooShort];"),
    ("slow rate shown as nothing", M + "session/another.rs", 'format!("Was this filmed at {rate} frames', 'format!("Was this filmed at {rate:.0} frames'),
    ("picture moves while a line is drawn", "crates/app/src/ui/video.rs", "*screen.room.insert(before.unwrap_or(now))", "*screen.room.insert(before.filter(|_| false).unwrap_or(now))"),
    ("one of several objects is taken", T + "model.rs", "if session.has_several() {", "if session.has_several() && false {"),
    ("another object is not noticed", T + "words.rs", "if objects.windows(2).any(|two| two[0] != two[1]) {", "if objects.windows(2).any(|two| two[0] != two[1] && false) {"),
    ("place of the zero not mentioned", T + "words.rs", "(place == 0).then_some(SAME_ZERO)", "(place == 99).then_some(SAME_ZERO)"),
    ("moved zero kept as a warning", T + "model.rs", "&& Some(text) != moved.as_ref()", "&& (true || Some(text) != moved.as_ref())"),
]
missed = 0
for at, (name, path, old, new) in enumerate(RULES, 1):
    count = f"{at}/{len(RULES)}"
    text = open(path).read()
    if text.count(old) != 1:
        tell(count, "BAD RULE", name); missed += 1; continue
    which = ["--test", "repeats"] if "/ui/" in path else ["--lib", "--", "repeats", "another"]
    open(path, "w").write(text.replace(old, new))
    try:
        done = subprocess.run(["cargo", "test", "--locked", "-p", "tracker-app"] + which, capture_output=True, text=True, timeout=900)
    except subprocess.TimeoutExpired:
        tell(count, "HUNG", name); missed += 1; continue
    finally:
        open(path, "w").write(text)
    failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", done.stdout, re.M)))
    if failed:
        tell(count, "noticed:", name, "by", ", ".join(f.split("::")[-1] for f in failed))
    else:
        missed += 1
        tell(count, "NOT NOTICED", name, done.stderr[-1500:])
tell(len(RULES) - missed, "of", len(RULES), "noticed")
sys.exit(missed > 0)
