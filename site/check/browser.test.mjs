// What a visitor meets: accessibility, narrow and zoomed windows, the keyboard,
// and the promise that nothing is loaded from or stored for anyone else.
import assert from 'node:assert/strict';
import { after, before, describe, test } from 'node:test';
import { AxeBuilder } from '@axe-core/playwright';
import { chromium } from 'playwright-core';
import { folders, pagesIn, serve } from './site.mjs';

// 320 is the narrowest that pages must fit without sideways scrolling, and 683
// is a 1366 laptop at 200 % zoom.
const widths = [320, 390, 683, 1366];

let browser;
before(async () => {
  browser = await chromium.launch({ channel: 'chrome' });
});
after(() => browser.close());

for (const [state, folder] of Object.entries(folders)) {
  const pages = await pagesIn(folder);
  describe(state, () => {
    let server;
    before(async () => {
      server = await serve(folder);
    });
    after(() => server.close());

    for (const { path } of pages) {
      test(`${path} passes axe in light and dark`, async () => {
        for (const colorScheme of ['light', 'dark']) {
          for (const width of [390, 1366]) {
            const context = await browser.newContext({
              colorScheme,
              reducedMotion: 'reduce',
              viewport: { width, height: 768 },
            });
            const page = await context.newPage();
            await page.goto(server.origin + path);
            const { violations, passes } = await new AxeBuilder({ page }).analyze();
            assert.ok(passes.length > 10, 'axe ran');
            const found = violations.map(({ id, nodes }) => `${id}: ${nodes.map((node) => node.html).join(' ')}`);
            assert.deepEqual(found, [], `${colorScheme}, ${width} wide`);
            await context.close();
          }
        }
      });

      test(`${path} never needs sideways scrolling`, async () => {
        for (const width of widths) {
          const page = await browser.newPage({ viewport: { width, height: 640 } });
          await page.goto(server.origin + path);
          const wide = await page.evaluate(() => document.documentElement.scrollWidth);
          assert.ok(wide <= width, `${wide} wide in a ${width} window`);
          await page.close();
        }
      });

      test(`${path} keeps the words in its drawings inside them`, async () => {
        const page = await browser.newPage();
        await page.goto(server.origin + path);
        const cut = await page.evaluate(() =>
          [...document.querySelectorAll('svg text')]
            .filter((words) => {
              const [box, view] = [words.getBBox(), words.ownerSVGElement.viewBox.baseVal];
              return box.x < 0 || box.y < 0 || box.x + box.width > view.width || box.y + box.height > view.height;
            })
            .map((words) => words.textContent),
        );
        assert.deepEqual(cut, []);
        await page.close();
      });

      test(`${path} loads and stores nothing for anyone else, and shows its focus`, async () => {
        const context = await browser.newContext();
        const page = await context.newPage();
        const problems = [];
        page.on('request', (request) => {
          if (!request.url().startsWith(server.origin)) problems.push(`asked for ${request.url()}`);
        });
        page.on('console', (message) => {
          if (path !== '/404.html') problems.push(message.text());
        });
        await page.goto(server.origin + path);
        const stored = await page.evaluate(() => localStorage.length + sessionStorage.length);
        assert.deepEqual([problems, await context.cookies(), stored], [[], [], 0]);
        assert.equal(await page.locator('script:not([type="application/ld+json"])').count(), 0);

        await page.keyboard.press('Tab');
        assert.equal(await page.evaluate(() => document.activeElement.className), 'skip');
        const stops = await page.locator('a[href], [tabindex="0"]').count();
        for (let i = 1; i < stops; i += 1) {
          await page.keyboard.press('Tab');
          const seen = await page.evaluate(() => {
            const { outlineStyle, outlineWidth } = getComputedStyle(document.activeElement);
            return outlineStyle !== 'none' && parseFloat(outlineWidth) >= 2;
          });
          assert.ok(seen, `stop ${i} shows no focus`);
        }
        await context.close();
      });
    }
  });
}
