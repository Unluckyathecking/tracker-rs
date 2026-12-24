"""Put one part of the faster drawing back to the slow way: parts.py PART"""
import subprocess,sys
D="crates/core/src/synth/drawing.rs"; N="crates/core/src/synth/noise.rs"; Y="crates/core/src/synth.rs"
def r(p,a,b):
    s=open(p).read(); assert s.count(a)==1,(p,s.count(a),a); open(p,"w").write(s.replace(a,b))
w=sys.argv[1]
if w=="within": r(D,"    if (square - most).abs() > 1e-9 * most {","    if square.is_nan() && most > 0.0 {")
elif w=="grain": r(N,"        rounded(rough, self.error)\n","        rounded(rough, self.error).filter(|_| false)\n")
elif w=="turn": r(D,"        let local = Point::new(c * away.x - s * away.y, s * away.x + c * away.y);","        let _ = (s, c);\n        let local = away.rotated(self.back);"); r(D,"    centre: Point,\n","    centre: Point,\n    back: f64,\n"); r(D,"            centre: pose.centre,\n","            centre: pose.centre,\n            back: std::hint::black_box(-pose.angle),\n")
elif w=="fine": r(D,"|| self.fine.at(column * SUB + i, row * SUB + j)","|| super::ripples::RIPPLES.map(|(a, b, c)| (a * p.x + b * p.y + c).sin()).iter().sum()")
elif w=="twins": subprocess.run(["git","checkout","-q","73457ce","--","crates/core/tests/tracking_twins.rs"],check=True)
elif w=="planes": r(Y,"[(0, 1), (1, 2), (2, 2)] {\n            drawing.each","[(0, 1), (2, 2), (1, 2)] {\n            drawing.each")
else: assert w=="none",w
