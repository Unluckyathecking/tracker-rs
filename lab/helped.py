"""Make the tracker say what its rules make of the true place in every picture, for a lab run:
helped.py <track folder>. TRUTH names a file of time, x and y.

After each picture it is told the true place, so that every later one is judged as if all
before it had been found. No limit is changed: the answer printed is the program's own.
"""
import sys
from pathlib import Path

folder = Path(sys.argv[1])


def change(name, *swaps):
    text = (folder / name).read_text()
    for old, new in swaps:
        assert text.count(old) == 1, (name, old, text.count(old))
        text = text.replace(old, new)
    (folder / name).write_text(text)


change("look.rs", ("    fn read(&self, found: Match)", "    pub fn read(&self, found: Match)"))
change("outline.rs", (
    """        .filter_map(|radius| best_of_size(crop, click, radius)?.settled(crop, click))
""", """        .filter_map(|radius| best_of_size(crop, click, radius)?.settled(crop, click))
        .inspect(|o| println!("TELL CIRCLE radius {:.1} at {:.1},{:.1} edge {:.1}", o.radius, o.centre.x, o.centre.y, o.edge))
"""), (
    """        (f64::from(crop.linear(x, y)) - self.inside).abs() < 0.5 * self.edge
""", """        println!("TELL LIKE radius {:.1} here {:.1} inside {:.1} edge {:.1}", self.radius, crop.linear(x, y), self.inside, self.edge);
        (f64::from(crop.linear(x, y)) - self.inside).abs() < 0.5 * self.edge
"""))
change("find.rs", ("        found.extend(whole.iter().map(", """        println!("TELL PLANE {plane} small ones {:?}", specks.iter().map(|o| (o.radius, o.edge)).collect::<Vec<_>>());
        found.extend(whole.iter().map("""))
change("mod.rs", ("        let found = self.seek(&image, expected);\n", """        if let Some(there) = truth(time) {
            return Ok(self.helped(image, time, expected, there));
        }
        let found = self.seek(&image, expected);
"""), ("    fn seek(&self", """    fn helped(&mut self, image: Yuv, time: f64, expected: Pose, there: Point) -> Fix {
        let radius = self.object.radius * self.known.pose.size;
        let moved = expected.centre.distance(self.known.pose.centre);
        println!(
            "TELL STEP {time:.4} moving {} off {:.0} near {:.0} far {:.0} plane {} answer {:?}",
            self.known.rates.is_some(),
            expected.centre.distance(there),
            1.5 * radius + 0.5 * moved,
            if self.known.rates.is_some() { 4.0 * radius + 3.0 * moved } else { 8.0 * radius },
            self.object.plane,
            self.seek(&image, expected).map(|f| (f.score, f.centre.distance(there)))
        );
        let crops = self.crops(&image, there, 1.5 * radius);
        let mut best = Fix {
            centre: there,
            cov: Cov2::default(),
            score: 0.0,
            angle: expected.angle,
            size: expected.size,
        };
        for (name, look) in [("first", Some(&self.anchor)), ("recent", self.recent.as_ref())] {
            let Some(look) = look else { continue };
            let from = look.posed(Pose { centre: there, ..expected });
            let Some(fix) = look.view.refine(&crops, from).map(|m| look.read(m)) else {
                println!("TELL SEEN {name} none");
                continue;
            };
            println!(
                "TELL SEEN {name} score {:.3} size {:.3} was {:.3} away {:.1} sigma {:.2}",
                fix.score, fix.size, expected.size, fix.centre.distance(there), fix.cov.sigma_max()
            );
            if fix.score > best.score && fix.centre.distance(there) < 0.5 * radius {
                best = fix;
            }
        }
        self.misses = 0;
        self.accept(image, time, &best);
        best
    }

    fn seek(&self"""), ("/// The object's last known state.", """fn truth(time: f64) -> Option<Point> {
    let told = std::fs::read_to_string(std::env::var("TRUTH").ok()?).ok()?;
    told.lines().find_map(|l| {
        let v: Vec<f64> = l.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        ((v[0] - time).abs() < 2e-3).then(|| Point::new(v[1], v[2]))
    })
}

/// The object's last known state."""))
