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
  const pages = await build({ settings: { ...nothingYet, ...changes }, out });
  const read = (path) => readFile(join(out, path, 'index.html'), 'utf8');
  return { html: await read(''), read, pages, files: await readdir(out), out };
}

const facts = (html) => JSON.parse(/ld\+json">(.*?)<\/script>/.exec(html)[1])['@graph'].map((item) => item['@type']);

test('with nothing to get, the page says so and offers no button', async () => {
  const { html, files } = await home({});
  assert.match(html, /still being built/);
  assert.equal(html.match(/Being built/g).length, 2);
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
  assert.equal(await note({ downloads }), undefined);
});

test('no page mentions a browser version of ours until there is one', async () => {
  const downloads = { Windows: 'https://example.org/w.msi', macOS: 'https://example.org/m.dmg' };
  // Tracker has one, and teachers are told what ours does not run on.
  const allowed = [/<tr><th scope="row">In a browser<.*?<td>No<\/td><\/tr>/, '<h3>Chromebooks, tablets and phones</h3>\n<p>These are not supported.'];
  for (const changes of [{}, { downloads }]) {
    const { pages, out } = await home(changes);
    for (const { path } of pages) {
      const html = await readFile(join(out, path.endsWith('/') ? `${path}index.html` : path), 'utf8');
      const rest = allowed.reduce((text, words) => text.replace(words, ''), html);
      assert.doesNotMatch(path + rest, /browser|web page|web app|chromebook|nothing to install/i, path);
    }
  }
});

test('one download alone can be switched on', async () => {
  const { html } = await home({ downloads: { Windows: 'https://example.org/w.msi', macOS: null } });
  assert.match(html, /href="https:\/\/example\.org\/w\.msi">Download for Windows/);
  assert.match(html, /"operatingSystem":"Windows"/);
  assert.equal(html.match(/Being built/g).length, 1);
});

test('the pages in words match whichever versions exist', async () => {
  const stages = [
    [{}, 'Windows, macOS', 'No', 'There will be a version to install on Windows and macOS. Once'],
    [{ browserApp: 'https://example.org/app/' }, 'Windows (planned), macOS (planned)', 'Yes', 'There will be a version to install on Windows and macOS. Once'],
    [
      { downloads: { Windows: 'https://example.org/w.msi', macOS: null } },
      'Windows, macOS (planned)',
      'No',
      'There is a version to install on Windows. There will be a version to install on macOS. Once',
    ],
  ];
  for (const [changes, installs, browser, words] of stages) {
    const { read } = await home(changes);
    const compare = await read('compare');
    assert.ok(compare.includes(`<td>${installs}. Linux is planned for later</td>`), installs);
    assert.ok(compare.includes(`Tracker Online</a></td><td>${browser}</td>`), browser);
    assert.equal(compare.includes('(planned)</th>'), Object.keys(changes).length === 0);
    assert.ok((await read('teachers')).includes(words), words);
  }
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
