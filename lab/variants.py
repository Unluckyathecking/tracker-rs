"""Mixes of versions of kernel.rs, to see which change each new test needs.
variants.py <before> <first fix> <final> <folder>"""
import pathlib, sys

before, first, final = (pathlib.Path(p).read_text() for p in sys.argv[1:4])
folder = pathlib.Path(sys.argv[4])
MARK = "#[cfg(test)]"
START, END = "        let mut weights = Vec::with_capacity", "    /// Best places for the disc within"
BLANK = "if energy > BLANK * norm * norm {"


def once(text, old, new):
    assert text.count(old) == 1, old
    return text.replace(old, new)


def between(text):
    return text[text.index(START) : text.index(END)]


tests = final[final.index(MARK) :]
code = {
    "before": before.split(MARK)[0],
    "first": first.split(MARK)[0],
    "old_mean_new_blank": once(final.split(MARK)[0], between(final), between(first)),
    "new_mean_old_blank": once(final.split(MARK)[0], BLANK, "if energy > 1e-3 {"),
}
narrow = once(final, "            vec![0.0f64; across],\n            vec![0.0f64; across],\n            vec![0.0f64; across],", "            vec![0.0f32; across],\n            vec![0.0f64; across],\n            vec![0.0f64; across],")
narrow = once(narrow, "let (k, w, p) = (f64::from(k), f64::from(w), f64::from(*p));\n                        *b += k * p;", "*b += k * p;\n                        let (w, p) = (f64::from(w), f64::from(*p));")
narrow = once(narrow, "(b / energy.sqrt()) as f32", "b / energy.sqrt() as f32")
code["single_both"] = narrow.split(MARK)[0]
for name, text in code.items():
    (folder / f"{name}.rs").write_text(text + tests)
