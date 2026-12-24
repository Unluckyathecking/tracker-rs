// Small helpers for drawing. Every curve comes from its formula, not by eye.

export const n = (value) => String(Number(value.toFixed(1)));

export const range = (count) => Array.from({ length: count }, (_, i) => i);

/** Samples `f` evenly from `from` to `to`, as [t, f(t)] pairs. */
export const sample = (f, from, to, count = 48) =>
  range(count + 1).map((i) => {
    const t = from + ((to - from) * i) / count;
    return [t, f(t)];
  });

export const line = (points, attributes) =>
  `<path ${attributes} d="M${points.map(([x, y]) => `${n(x)} ${n(y)}`).join('L')}"/>`;

export const dot = ([x, y], r, attributes = '') => `<circle ${attributes} cx="${n(x)}" cy="${n(y)}" r="${r}"/>`;

export const text = (x, y, words, attributes = '') => `<text x="${n(x)}" y="${n(y)}"${attributes && ` ${attributes}`}>${words}</text>`;

export const svg = (width, height, label, body, className = '') =>
  `<svg${className && ` class="${className}"`} viewBox="0 0 ${width} ${height}" role="img" aria-label="${label}">${body}</svg>`;
