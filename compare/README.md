# Timing the stages

Makes H.264 clips of a ball on a known path and times each stage on them: opening,
the first picture, decoding, following, working out the motion, and jumping about.

    cargo run --release -- make clips 300
    cargo run --release -- time clips 5
    cargo run --release -- time clips 5 opening

Clips are 60 frames a second with a key frame each second, at about the bit rate a
phone uses. The ball does not spin, blur or pass behind anything, so this measures
speed on an easy case and says little about hard ones. Each repeat is a new
process, the clips take turns, and the first round is thrown away.

`make` also writes the true path. Positions run right and down from the top left
corner of the picture, so the middle of the first pixel is (0.5, 0.5).
