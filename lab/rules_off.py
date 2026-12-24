"""Let a lab run switch off one rule at a time: rules_off.py <track/mod.rs>. OFF names the rules."""
import sys

path = sys.argv[1]
text = open(path).read()


def swap(old, new):
    global text
    assert text.count(old) == 1, old
    text = text.replace(old, new)


swap("/// The object's last known state.", """fn off(rule: &str) -> bool {
    std::env::var("OFF").is_ok_and(|v| v.split('+').any(|r| r == rule || r == "all"))
}

/// The object's last known state.""")
swap("if fix.score < needed || resized {", """let needed = if off("alike") { 0.2 } else { needed };
        if fix.score < needed || (resized && !off("size")) {""")
swap("fix.score > VERY_ALIKE;\n        let pose", "fix.score > if off(\"alike\") { 0.2 } else { VERY_ALIKE };\n        let pose")
swap("(better && same).then_some", "(better && (same || off(\"first\"))).then_some")
swap("if self.misses > 0 {\n            // Something", "if self.misses > 0 && !off(\"after\") {\n            // Something")
swap("        const ALMOST_AS_GOOD: f64 = 0.1;", "        const ALMOST_AS_GOOD: f64 = 0.1;\n        if off(\"twin\") {\n            return Ok(fix);\n        }")
swap("} else if fix.cov.sigma_max() > MAX_SIGMA {", "} else if fix.cov.sigma_max() > MAX_SIGMA && !off(\"vague\") {")
open(path, "w").write(text)
