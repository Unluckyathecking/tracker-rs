"""Make the tracker print its own numbers for every step: tell.py <track/mod.rs>. For a lab run only."""
import sys

path = sys.argv[1]
text = open(path).read()
old = """        let found = self.seek(&image, expected);
        self.tied ="""
assert text.count(old) == 1
text = text.replace(old, """        self.tell(&image, time, expected);
        let found = self.seek(&image, expected);
        println!("TELL   answer {found:?}");
        self.tied =""")
old = "    fn seek(&self"
assert text.count(old) == 1
text = text.replace(old, """    fn tell(&self, image: &Yuv, time: f64, expected: Pose) {
        let radius = self.object.radius * self.known.pose.size;
        let moved = expected.centre.distance(self.known.pose.centre);
        let reach = if radius < 30.0 { 4.0 * radius + 3.0 * moved } else { 1.5 * radius };
        let truth = std::env::var("TRUTH").ok().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        let truth = truth.lines().find_map(|l| {
            let v: Vec<f64> = l.split_whitespace().filter_map(|w| w.parse().ok()).collect();
            ((v[0] - time).abs() < 2e-3).then(|| Point::new(v[1], v[2]))
        });
        println!(
            "TELL {time:.4} expected {:.1},{:.1} moving {} plane {} misses {} truth {truth:?}",
            expected.centre.x, expected.centre.y, self.known.rates.is_some(), self.object.plane, self.misses
        );
        let crops = self.crops(image, expected.centre, reach);
        for (name, look) in [("first", Some(&self.anchor)), ("recent", self.recent.as_ref())] {
            let Some(look) = look else { continue };
            let from = look.posed(expected);
            for c in look.view.search(&crops, from, reach).iter().take(4) {
                let fine = look.view.refine(&crops, Pose { centre: c.centre, ..from });
                println!(
                    "TELL   {name} coarse {:.3} at {:.1},{:.1} fine {:?}",
                    c.score, c.centre.x, c.centre.y,
                    fine.map(|m| (m.score, m.pose.centre.x, m.pose.centre.y, m.pose.size))
                );
            }
            if let Some(there) = truth {
                let fine = look.view.refine(&crops, look.posed(Pose { centre: there, ..expected }));
                println!(
                    "TELL   {name} from the true place {:?}",
                    fine.map(|m| (m.score, m.pose.centre.x, m.pose.centre.y, m.pose.size))
                );
            }
        }
    }

    fn seek(&self""")
open(path, "w").write(text)
