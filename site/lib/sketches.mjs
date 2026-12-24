// Sketch graphs: the shape to look for, with no numbers to copy.
import { curves } from './curves.mjs';
import { dot, line, n, sample, svg, text } from './draw.mjs';

const size = { w: 400, h: 236 };
const plot = { left: 16, right: 384, top: 34, bottom: 204 };
const X = (t) => plot.left + (plot.right - plot.left) * t;
/** Places a value from 0 to 1, or from -1 to 1 when `middle` is set. */
const Y = (v, middle) => {
  const part = middle ? (v * 0.88 + 1) / 2 : v * 0.9 + 0.03;
  return plot.bottom - (plot.bottom - plot.top) * part;
};
const place = (points, middle) => points.map(([t, v]) => [X(t), Y(v, middle)]);

const curve = (f, from = 0, to = 1, middle = false) =>
  line(place(sample(f, from, to, 120), middle), 'class="fit"');
const points = (f, count, { from = 0, to = 1, middle = false } = {}) =>
  `<g class="points">${place(sample(f, from, to, count - 1), middle).map((at) => dot(at, 4)).join('')}</g>`;
const band = (from, to) =>
  `<rect class="band" x="${n(X(from))}" y="${plot.top}" width="${n(X(to) - X(from))}" height="${plot.bottom - plot.top}"/>`;

function sketch({ up, across = 'Time', middle, label, body }) {
  const axis = middle ? Y(0, true) : plot.bottom;
  const axes = `<path class="axis" d="M${plot.left} ${plot.top - 6}V${plot.bottom}M${plot.left} ${n(axis)}H${plot.right}"/>`;
  return svg(
    size.w,
    size.h,
    label,
    `${axes}${text(plot.left - 8, 18, up)}${text(plot.right, plot.bottom + 24, across, 'text-anchor="end"')}${body}`,
    'sketch',
  );
}

const fallPosition = () =>
  sketch({
    up: 'Height',
    label: 'Sketch of height against time for a falling ball. The curve starts level and gets steeper and steeper.',
    body: curve(curves.fallen) + points(curves.fallen, 14) + text(X(0.36), Y(0.36), 'Steeper and', 'text-anchor="middle"') + text(X(0.36), Y(0.36) + 19, 'steeper', 'text-anchor="middle"'),
  });

function fallVelocity() {
  const [a, b, c] = [
    [0.4, 0.4],
    [0.8, 0.4],
    [0.8, 0.8],
  ];
  return sketch({
    up: 'Downward velocity',
    label: 'Sketch of downward velocity against time for a falling ball. The points lie along a straight sloping line, and a triangle marks its gradient, which is the acceleration.',
    body:
      line(place([a, b, c]), 'class="measure"') +
      curve(curves.fallSpeed) +
      points(curves.fallSpeed, 14) +
      text(X(0.98), Y(0.22), 'Gradient = acceleration', 'text-anchor="end"'),
  });
}

function collision() {
  const squares = place(sample(curves.light, 0, 1, 15)).map(
    ([x, y]) => `<rect x="${n(x - 4)}" y="${n(y - 4)}" width="8" height="8"/>`,
  );
  return sketch({
    up: 'Position along the line of travel',
    label: 'Sketch of position against time for two balls. Ball A moves steadily, then more slowly after the collision. Ball B stays still, then moves off faster than A. Each has one straight line before the collision and another after it.',
    body:
      band(curves.hit - 0.04, curves.hit + 0.04) +
      line(place(sample(curves.heavy, 0, 1, 100)), 'class="measured"') +
      line(place(sample(curves.light, 0, 1, 100)), 'class="fit"') +
      points(curves.heavy, 16) +
      `<g class="other">${squares.join('')}</g>` +
      text(X(0.24), Y(0.03), 'Ball A') +
      text(X(0.04), Y(0.42) - 14, 'Ball B') +
      text(X(curves.hit) + 24, Y(0.02), 'Collision: leave this out'),
  });
}

/** An oscillation with its period measured across several cycles. */
function oscillation({ up, label, count }) {
  const from = 0.25 / curves.cycles;
  const to = from + 3 / curves.cycles;
  const top = plot.top + 2;
  const mark = `M${n(X(from))} ${n(Y(0, true))}V${top}H${n(X(to))}V${n(Y(0, true))}`;
  return sketch({
    up,
    middle: true,
    label,
    body:
      `<path class="measure" d="${mark}"/>` +
      curve(curves.fading, 0, 1, true) +
      points(curves.fading, count, { middle: true }) +
      text(X((from + to) / 2), top - 8, '3 periods', 'text-anchor="middle"'),
  });
}

const pendulum = () =>
  oscillation({
    up: 'Sideways',
    count: 49,
    label: 'Sketch of sideways position against time for a pendulum. It is a smooth wave that shrinks slowly. Three whole periods are marked, from one crossing of the middle to the matching crossing three swings later.',
  });

const spring = () =>
  oscillation({
    up: 'Height',
    count: 49,
    label: 'Sketch of height against time for a mass on a spring. It is a smooth wave about the rest position that shrinks slowly. Three whole periods are marked.',
  });

function springAcceleration() {
  const f = (t) => 1 - 2 * t;
  return sketch({
    up: 'Acceleration',
    across: 'Displacement',
    middle: true,
    label: 'Sketch of acceleration against displacement for a mass on a spring. The points lie along a straight line that slopes downwards through the origin.',
    body:
      `<path class="axis" d="M${n(X(0.5))} ${plot.top}V${plot.bottom}"/>` +
      curve(f, 0.04, 0.96, true) +
      points(f, 13, { from: 0.04, to: 0.96, middle: true }) +
      text(X(0.56), Y(0.7, true), 'Straight line') +
      text(X(0.56), Y(0.7, true) + 19, 'through the origin'),
  });
}

const steadyFrom = 0.45;

const sinkPosition = () =>
  sketch({
    up: 'Height',
    label: 'Sketch of height against time for a ball sinking in a liquid. The line curves at the start, then becomes straight. The straight part is shaded.',
    body: band(steadyFrom, 1) + curve(curves.sinkHeight) + points(curves.sinkHeight, 18) + text(X(steadyFrom) + 10, Y(0.86), 'Straight: use this part'),
  });

const sinkVelocity = () =>
  sketch({
    up: 'Downward velocity',
    label: 'Sketch of downward velocity against time for a ball sinking in a liquid. It rises quickly, then levels off at the terminal velocity. The level part is shaded.',
    body: band(steadyFrom, 1) + curve(curves.sinkSpeed) + points(curves.sinkSpeed, 18) + text(X(steadyFrom) + 10, Y(0.72), 'Level: terminal velocity'),
  });

const figure = (caption, ...drawings) =>
  `<figure class="sketches">${drawings.join('')}<figcaption>${caption}</figcaption></figure>`;

export const sketches = {
  'free-fall': () => figure('Sketches of the shapes to expect, not real data.', fallPosition(), fallVelocity()),
  collisions: () => figure('A sketch of the shape to expect, not real data.', collision()),
  pendulum: () => figure('A sketch of the shape to expect, not real data.', pendulum()),
  spring: () => figure('Sketches of the shapes to expect, not real data.', spring(), springAcceleration()),
  liquid: () => figure('Sketches of the shapes to expect, not real data.', sinkPosition(), sinkVelocity()),
};

const minis = {
  'free-fall': [[curves.fallen, 'fit']],
  collisions: [[curves.heavy, 'measured'], [curves.light, 'fit']],
  pendulum: [[(t) => (curves.swing(t) + 1) / 2, 'fit']],
  spring: [[(t) => (Math.exp(-1.6 * t) * curves.swing(t) + 1) / 2, 'fit']],
  liquid: [[curves.sinkHeight, 'fit']],
};

/** A thumbnail of the graph each guide ends in. */
export function mini(slug) {
  const drawn = minis[slug].map(([f, className]) =>
    line(sample(f, 0, 1, 80).map(([t, v]) => [12 + 76 * t, 48 - 38 * v]), `class="${className}"`),
  );
  return `<svg class="mini" viewBox="0 0 96 60" width="96" height="60" aria-hidden="true" focusable="false"><path class="axis" d="M8 6V52H92"/>${drawn.join('')}</svg>`;
}
