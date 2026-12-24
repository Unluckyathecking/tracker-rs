// The opening picture: a thrown ball in a video beside its graph. Both use one
// height scale, so each ball is level with its own point.
import { dot, line, n, range, sample, svg, text } from './draw.mjs';

const g = 9.81;
const speedUp = 4.9; // m/s, which brings the ball back after 1 s
const height = (t) => speedUp * t - (g * t * t) / 2;
const times = range(16).map((i) => i / 15); // every other frame at 30 a second
const now = 11 / 15;
const highest = 1.32; // m, the top of both pictures

const label =
  'On the left, a video of a ball thrown upwards beside a metre rule, with a mark where the ball was in each frame. ' +
  'On the right, a graph of its height against time. The points rise, level off and fall along a smooth curve. ' +
  'A line joins the ball to the point for the same moment.';

function video({ split, h, base, y, ballX, ruleX, ball }) {
  const ticks = range(11).map((i) => `M${ruleX} ${n(y(i / 10))}h${i % 5 ? 5 : 10}`);
  return `<rect class="film" width="${split}" height="${h}"/>
<path class="bench" d="M0 ${n(base + ball)}H${split}V${h}H0z"/>
<rect class="rule" x="${ruleX}" y="${n(y(1))}" width="14" height="${n(base - y(1))}"/>
<path class="ticks" d="${ticks.join('')}"/>
${text(ruleX + 22, y(1) + 5, '1 m', 'class="on-film"')}
<g class="frames ghost">${times.map((t) => dot([ballX(t), y(height(t))], ball * 0.42)).join('')}</g>
${dot([ballX(now), y(height(now))], ball, 'class="ball"')}`;
}

function graph({ w, split, y, base, left, x }) {
  const levels = [0, 0.5, 1];
  const seconds = [0, 0.5, 1];
  return `<rect class="sheet" x="${split}" width="${w - split}" height="100%"/>
<path class="grid" d="${levels.map((m) => `M${left} ${n(y(m))}H${n(x(1) + 8)}`).join('')}${seconds.map((s) => `M${n(x(s))} ${n(y(1.26))}V${n(base)}`).join('')}"/>
${levels.map((m) => text(left - 8, y(m) + 5, m, 'text-anchor="end"')).join('')}
${seconds.map((s) => text(x(s), base + 20, s, 'text-anchor="middle"')).join('')}
${text(left, y(1.26) - 12, 'Height in metres')}
${text(x(1) + 8, base + 40, 'Time in seconds', 'text-anchor="end"')}
${line(sample((t) => height(t), 0, 1).map(([t, m]) => [x(t), y(m)]), 'class="fit"')}
<g class="frames points">${times.map((t) => dot([x(t), y(height(t))], 4.5)).join('')}</g>`;
}

/** The moment being shown: a line from the ball to its point. */
function moment({ split, y, ballX, x, ball }) {
  const level = n(y(height(now)));
  return `<g class="moment"><path class="link-film" d="M${n(ballX(now) + ball)} ${level}H${split}"/>
<path class="link-sheet" d="M${split} ${level}H${n(x(now) - 9)}"/>
${dot([x(now), y(height(now))], 9, 'class="ring"')}</g>`;
}

function picture({ w, h, split, left, throwFrom, throwTo, ruleX, ball, className }) {
  const base = h - 56;
  const y = (m) => base - ((base - 14) * m) / highest;
  const x = (t) => left + (w - 28 - left) * t;
  const ballX = (t) => throwFrom + (throwTo - throwFrom) * t;
  const plan = { w, h, split, left, base, ruleX, ball, x, y, ballX };
  return svg(w, h, label, video(plan) + graph(plan) + moment(plan), className);
}

/** A wide drawing, and an upright one for phones. The style sheet shows one. */
export const hero = () =>
  picture({ w: 1080, h: 430, split: 500, left: 560, throwFrom: 150, throwTo: 430, ruleX: 44, ball: 17, className: 'wide' }) +
  picture({ w: 360, h: 380, split: 142, left: 172, throwFrom: 62, throwTo: 120, ruleX: 12, ball: 12, className: 'narrow' });
