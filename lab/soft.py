"""Read the place clicked a pixel to either side too."""
p = 'crates/core/src/track/outline.rs'
s = open(p).read()
def r(a, b):
    global s
    assert s.count(a) == 1, (a, s.count(a))
    s = s.replace(a, b)
r('''        let (x, y) = crop.inside(click);
        (f64::from(crop.linear(x, y)) - self.inside).abs() < 0.5 * self.edge
''', '''        (self.nearest(crop, click) - self.inside).abs() < 0.5 * self.edge
''')
r('''    /// Whether the place clicked looks like the inside of this.''', '''    /// Of the values at the click and a pixel from it, the one most like the inside.
    fn nearest(&self, crop: &Crop, click: Point) -> f64 {
        let ways = (0..AROUND).step_by(4).map(|k| click + towards(k));
        std::iter::once(click)
            .chain(ways)
            .map(|p| {
                let (x, y) = crop.inside(p);
                f64::from(crop.linear(x, y))
            })
            .min_by(|a, b| (a - self.inside).abs().total_cmp(&(b - self.inside).abs()))
            .unwrap_or(self.inside)
    }

    /// Whether the place clicked looks like the inside of this.''')
assert s.count("        let here = value(click);\n") == 2
i = s.index("        let here = value(click);\n")
s = s[:i] + "        let here = self.nearest(crop, click);\n" + s[i + len("        let here = value(click);\n"):]
open(p, 'w').write(s)
