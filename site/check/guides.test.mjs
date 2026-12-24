// What every practical guide must hold, and the physics behind its sketches.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { curves } from '../lib/curves.mjs';
import { folders, pagesIn } from './site.mjs';

const names = ['free-fall', 'collisions', 'pendulum', 'spring', 'liquid'];
const sections = ['film', 'scale', 'graph', 'mistakes', 'uncertainty', 'course'];

const pages = await pagesIn(folders['as it is now']);
const page = (path) => pages.find((found) => found.path === path)?.html;

for (const name of names) {
  test(`the ${name} guide has every section, and claims no approval`, () => {
    const html = page(`/guides/${name}/`);
    for (const id of sections) {
      assert.ok(html.includes(`<h2 id="${id}">`), id);
      assert.ok(html.includes(`<li><a href="#${id}">`), `${id} in the contents`);
    }
    assert.match(html, /<strong>Safety\.<\/strong>/);
    assert.match(html, /No exam board has checked or approved this guide/);
    assert.match(html, /not real data/);
    assert.match(html, /"@type":"LearningResource"/);
    assert.ok(page('/guides/').includes(`href="/guides/${name}/"`));
    assert.ok(page('/').includes(`href="/guides/${name}/"`));
  });
}

test('each guide says the program is unfinished, until it is not', async () => {
  const finished = await pagesIn(folders['everything on']);
  for (const path of ['/guides/', ...names.map((name) => `/guides/${name}/`)]) {
    const said = /Open Physics Tracker is still being built\. To analyse a video today, use <a/;
    assert.match(page(path), said);
    assert.doesNotMatch(finished.find((found) => found.path === path).html, said);
  }
});

const slope = (f, t, step = 1e-5) => (f(t + step) - f(t - step)) / (2 * step);
const near = (a, b, message) => assert.ok(Math.abs(a - b) < 1e-3, `${message}: ${a} and ${b}`);

test('each velocity sketch is the gradient of its position sketch', () => {
  const sinking = slope(curves.sinkHeight, 0.99) / curves.sinkSpeed(0.99);
  for (const t of [0.1, 0.3, 0.6, 0.9]) {
    near(slope(curves.fallen, t), -2 * curves.fallSpeed(t), 'falling');
    near(slope(curves.sinkHeight, t), sinking * curves.sinkSpeed(t), 'sinking');
  }
});

test('the collision sketch keeps momentum and kinetic energy, for masses 2 and 1', () => {
  const [before, after] = [curves.hit - 0.1, curves.hit + 0.1].map((t) => [slope(curves.heavy, t), slope(curves.light, t)]);
  const momentum = ([heavy, light]) => 2 * heavy + light;
  const energy = ([heavy, light]) => 2 * heavy ** 2 + light ** 2;
  near(momentum(before), momentum(after), 'momentum');
  near(energy(before), energy(after), 'energy');
});
