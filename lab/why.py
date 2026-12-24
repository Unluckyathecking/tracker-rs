"""Print what was found, for the lab only."""
import subprocess
p = 'crates/core/src/track/find.rs'
s = open(p).read()
a = "impl Object {\n"
assert s.count(a) == 1
lab = subprocess.run(['git', 'show', 'HEAD:lab/why.rs.txt'], capture_output=True, text=True, check=True).stdout
open(p, 'w').write(s.replace(a, a + lab))
