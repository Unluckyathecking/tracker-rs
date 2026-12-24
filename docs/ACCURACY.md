# Accuracy

## The period of a pendulum

**Inside three of eight real recordings, the ± on the period was too small. We don't know why.** The program notices that the curve doesn't quite fit in all eight, and says so.

Each recording was tracked from start to finish and a damped sine was fitted to the whole of it, then to each half. The two halves show the same pendulum, so their periods should agree within their ±. A larger swing takes slightly longer, so that was taken out of each half first.

Every ± here is a 95 % interval.

| Recording | Period (s) | ± on that period (ms) | Halves differ by (ms) | Share of the period | ± on that difference (ms) | Agree? |
| --- | --- | --- | --- | --- | --- | --- |
| 45-01 | 1.4249 | 3.9 | 2.7 | 0.19 % | 4.9 | Yes |
| 45-02 | 1.4209 | 3.3 | 5.3 | 0.37 % | 6.7 | Yes |
| 45-03 | 1.4205 | 3.9 | 10.0 | 0.70 % | 5.5 | **No** |
| 90-03 | 1.9736 | 1.0 | 2.2 | 0.11 % | 4.2 | Yes |
| 90-04 | 1.9716 | 0.9 | 3.3 | 0.17 % | 3.0 | **No** |
| 150-03 | 2.5405 | 2.8 | 8.7 | 0.34 % | 6.8 | **No** |
| 150-04 | 2.5377 | 1.4 | 7.5 | 0.30 % | 8.1 | Yes |
| 150-05 | 2.5375 | 0.9 | 4.1 | 0.16 % | 6.5 | Yes |

The first number in each name is the pendulum's length as its authors label it. We didn't compare the periods with those lengths. A ninth recording was left out because the bob was lost after 26 pictures.

### What to do

Time many small swings and repeat the recording. The spread between recordings can show more than the ± of one.

### What it isn't

- **Repeated pictures.** Some pictures in these files are copies of the one before. Leaving out every picture shown at the wrong time moved the periods by 0.26 ms at most, and the halves differed by as much as before.
- **Swings that get smaller, air drag, or a camera off to one side.** These were tested on made-up swings with the size, fading and length of the real ones. Drag was even, or grew with the square of the speed, or half of each. The camera was up to 20 degrees off. Halves then differed by 2.1 ms at most for 45, 0.9 ms for 90 and 0.6 ms for 150.

Two recordings of the same pendulum can also disagree in opposite directions: in 150-03 the second half was 8.7 ms shorter, and in 150-04 it was 7.5 ms longer. Drag, size and camera angle would push both the same way.

### Where the recordings come from

Delfys75, by Castañeda Garcia, Warchocki, van Gemert, Brinks and Tömen, <https://arxiv.org/abs/2410.01376>, MIT licence. None of the footage is kept here.
