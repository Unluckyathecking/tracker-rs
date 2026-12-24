// The motions behind the sketches, each worked out from its formula. Time runs
// from 0 to 1 and the values are scaled to fit, so none of these are data.

const cycles = 4;
const swing = (t) => Math.cos(2 * Math.PI * cycles * t);
const fading = (t) => Math.exp(-0.45 * t) * swing(t);

// A ball of twice the mass hits a still one, elastically and head on. Its
// velocity drops to a third, and the other leaves at four thirds of it.
const hit = 0.45;
const heavy = (t) => (t < hit ? t : hit + (t - hit) / 3);
const light = (t) => 0.55 + (t < hit ? 0 : ((t - hit) * 4) / 3);

// Drag in proportion to speed, with time constant `tau`.
const tau = 0.12;
const sinkSpeed = (t) => 1 - Math.exp(-t / tau);
const sunk = (t) => (t - tau * sinkSpeed(t)) / (1 - tau);

export const curves = {
  cycles,
  hit,
  fallen: (t) => 1 - t * t,
  fallSpeed: (t) => t,
  swing,
  fading,
  heavy: (t) => heavy(t) / 1.3,
  light: (t) => light(t) / 1.3,
  sinkSpeed,
  sinkHeight: (t) => 1 - sunk(t),
};
