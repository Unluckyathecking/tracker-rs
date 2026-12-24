// Links inside the site, what search engines see, and size.
import assert from 'node:assert/strict';
import { readFile, stat } from 'node:fs/promises';
import { join } from 'node:path';
import { test } from 'node:test';
import { gzipSync } from 'node:zlib';
import { folders, pagesIn } from './site.mjs';

// A page, its style sheets and icon, as sent. At this size it opens in about a
// second on a slow phone connection.
const PAGE_BUDGET = 30 * 1024;

const all = (html, pattern) => [...html.matchAll(pattern)].map((match) => match[1]);
const idsIn = (html) => all(html, /\sid="([^"]+)"/g);

for (const [state, folder] of Object.entries(folders)) {
  const pages = await pagesIn(folder);
  const byPath = new Map(pages.map((page) => [page.path, page]));

  test(`links inside the site lead somewhere (${state})`, async () => {
    assert.ok(pages.length > 1);
    for (const { path, html } of pages) {
      for (const link of all(html, /\s(?:href|src)="([^"]+)"/g)) {
        if (/^(https:|mailto:)/.test(link)) continue;
        const [target, id] = link.split('#');
        const page = target ? byPath.get(target) : byPath.get(path);
        if (page && id) assert.ok(idsIn(page.html).includes(id), `${path}: nothing is called ${link}`);
        if (!page) await assert.doesNotReject(stat(join(folder, target)), `${path}: ${link} is missing`);
      }
    }
  });

  test(`names used inside a page are unique (${state})`, () => {
    for (const { path, html } of pages) {
      const ids = idsIn(html);
      assert.equal(new Set(ids).size, ids.length, path);
    }
  });

  test(`titles and descriptions suit search results (${state})`, () => {
    const seen = new Set();
    for (const { path, html } of pages) {
      const [title] = all(html, /<title>([^<]+)</g);
      const [description] = all(html, /name="description" content="([^"]+)"/g);
      assert.ok(title.length <= 70, `${path}: the title has ${title.length} characters`);
      assert.ok(description.length >= 70 && description.length <= 170, `${path}: ${description.length}`);
      assert.equal(all(html, /<(h1)[\s>]/g).length, 1, `${path}: one main heading`);
      assert.ok(!seen.has(title) && !seen.has(description), `${path}: repeats another page`);
      seen.add(title).add(description);
    }
  });

  test(`every page is within the size budget (${state})`, async () => {
    for (const { path, html } of pages) {
      const linked = all(html, /<link rel="(?:stylesheet|icon)" href="([^"]+)"/g);
      assert.equal(linked.length, 3, path);
      const files = await Promise.all(linked.map((name) => readFile(join(folder, name))));
      const size = [Buffer.from(html), ...files].reduce((sum, file) => sum + gzipSync(file).length, 0);
      console.log(`${path} ${(size / 1024).toFixed(1)} KB`);
      assert.ok(size <= PAGE_BUDGET, `${path} is ${size} bytes`);
    }
  });
}
