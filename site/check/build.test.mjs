// What the generator does with the settings.
import assert from 'node:assert/strict';
import { mkdtemp, readFile, readdir } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { build, checkSettings } from '../build.mjs';
import { fill, readPage } from '../lib/template.mjs';

const nothingYet = {
  siteUrl: null,
  repository: 'https://example.org/code',
  browserApp: null,
  downloads: { Windows: null, macOS: null },
};

async function home(changes) {
  const out = await mkdtemp(join(tmpdir(), 'site-'));
  await build({ settings: { ...nothingYet, ...changes }, out });
  const read = (path) => readFile(join(out, path, 'index.html'), 'utf8');
  return { html: await read(''), read, files: await readdir(out), out };
}

const facts = (html) => JSON.parse(/ld\+json">(.*?)<\/script>/.exec(html)[1])['@graph'].map((item) => item['@type']);

test('with nothing to get, the page says so and offers no button', async () => {
  const { html, files } = await home({});
  assert.match(html, /still being built/);
  assert.equal(html.match(/Being built/g).length, 3);
  assert.doesNotMatch(html, /class="button"|canonical/);
  assert.ok(!facts(html).includes('SoftwareApplication'));
  assert.ok(!files.includes('sitemap.xml'));
});

test('the browser version alone can be switched on', async () => {
  const { html } = await home({ browserApp: 'https://example.org/app/' });
  assert.match(html, /<a class="button" href="https:\/\/example\.org\/app\/">Open it in your browser/);
  assert.doesNotMatch(html, /still being built|Download it/);
  assert.equal(html.match(/Being built/g).length, 2);
  assert.ok(facts(html).includes('SoftwareApplication'));
});

test('the privacy page says what is unfinished until nothing is', async () => {
  const browserApp = 'https://example.org/app/';
  const downloads = { Windows: 'https://example.org/w.msi', macOS: 'https://example.org/m.dmg' };
  const note = async (changes) => /class="note">(.*?) still being built/.exec(await (await home(changes)).read('privacy'))?.[1];
  assert.equal(await note({}), 'The program is');
  assert.equal(await note({ browserApp }), 'Some versions of the program are');
  assert.equal(await note({ browserApp, downloads }), undefined);
});

test('one download alone can be switched on', async () => {
  const { html } = await home({ downloads: { Windows: 'https://example.org/w.msi', macOS: null } });
  assert.match(html, /href="https:\/\/example\.org\/w\.msi">Download for Windows/);
  assert.match(html, /"operatingSystem":"Windows"/);
  assert.equal(html.match(/Being built/g).length, 2);
});

test('the pages in words match whichever versions exist', async () => {
  const stages = [
    [{}, 'Windows, macOS', 'Yes', 'There will be a version to install on Windows and macOS. Once'],
    [{ browserApp: 'https://example.org/app/' }, 'Windows (planned), macOS (planned)', 'Yes', 'There will be a version to install on Windows and macOS. Once'],
    [
      { downloads: { Windows: 'https://example.org/w.msi', macOS: null } },
      'Windows, macOS (planned)',
      'Planned',
      'There is a version to install on Windows. There will be a version to install on macOS. Once',
    ],
  ];
  for (const [changes, installs, browser, words] of stages) {
    const { read } = await home(changes);
    const compare = await read('compare');
    assert.ok(compare.includes(`<td>${installs}. Linux is planned for later</td>`), installs);
    assert.ok(compare.includes(`Tracker Online</a></td><td>${browser}. <a href="/browser/">`), browser);
    assert.equal(compare.includes('(planned)</th>'), Object.keys(changes).length === 0);
    assert.ok((await read('teachers')).includes(words), words);
  }
});

test('every page that offers the browser version or filming advice leads to its limits', async () => {
  const guides = ['', 'free-fall', 'collisions', 'pendulum', 'spring', 'liquid'].map((name) => join('guides', name));
  for (const browserApp of [null, 'https://example.org/app/']) {
    const { html, read } = await home({ browserApp });
    for (const page of [html, await read('teachers'), await read('compare')]) assert.match(page, /href="\/browser\/"/);
    for (const guide of guides) assert.match(await read(guide), /href="\/browser\/#hevc"/, guide);
    const limits = await read('browser');
    assert.equal(limits.includes('The browser version is still being built.'), browserApp === null);
    assert.match(limits, /does not rely on the browser\. It is still being built too\./);
  }
});

test('the page of limits leads to the installed program once there is one', async () => {
  const { read } = await home({ downloads: { Windows: 'https://example.org/w.msi', macOS: null } });
  assert.match(await read('browser'), /If you have already filmed, <a href="\/#get">use that<\/a>/);
});

test('a public address gives a site map that leaves out the error page', async () => {
  const { html, out } = await home({ siteUrl: 'https://example.org/' });
  const map = await readFile(join(out, 'sitemap.xml'), 'utf8');
  assert.match(html, /<link rel="canonical" href="https:\/\/example\.org\/">/);
  assert.match(map, /<loc>https:\/\/example\.org\/privacy\/<\/loc>/);
  assert.doesNotMatch(map, /404/);
});

test('a mistyped address stops the build', () => {
  assert.throws(() => checkSettings({ ...nothingYet, browserApp: 'example.org' }), /browserApp/);
  assert.throws(() => checkSettings({ ...nothingYet, downloads: { macOS: '' } }), /macOS/);
});

test('conditions can sit inside one another', () => {
  const page = '{{if a}}A{{if b}}B{{else}}b{{end}}{{else}}a{{end}} {{name}}';
  assert.equal(fill(page, { a: true, b: false }, { name: 'x' }), 'Ab x');
  assert.equal(fill(page, { a: false, b: true }, { name: 'x' }), 'a x');
});

test('a misspelt name, condition or missing title stops the build', () => {
  assert.throws(() => fill('{{nmae}}', {}, { name: 'x' }), /nmae/);
  assert.throws(() => fill('{{if raedy}}x{{end}}', { ready: true }, {}), /raedy/);
  assert.throws(() => readPage('<!--\ntitle: T\n-->\n', 'page.html'), /page.html: the page has no description/);
});
