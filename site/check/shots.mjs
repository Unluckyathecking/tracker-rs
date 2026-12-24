// Pictures of every page, cut into window-sized pieces so they can be read.
import { mkdir } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
import { chromium } from 'playwright-core';
import { folders, pagesIn, serve } from './site.mjs';

const out = fileURLToPath(new URL('../shots', import.meta.url));
const sizes = {
  phone: { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, colorScheme: 'light' },
  'phone-dark': { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, colorScheme: 'dark' },
  laptop: { viewport: { width: 1366, height: 768 }, colorScheme: 'light' },
  'laptop-dark': { viewport: { width: 1366, height: 768 }, colorScheme: 'dark' },
  // What a 1366 by 768 laptop shows at 200 % zoom.
  zoom200: { viewport: { width: 683, height: 384 }, deviceScaleFactor: 2, colorScheme: 'light' },
};

async function shoot(browser, origin, state, path) {
  for (const [size, options] of Object.entries(sizes)) {
    const { width, height } = options.viewport;
    const page = await browser.newPage({ ...options, reducedMotion: 'reduce' });
    await page.goto(origin + path);
    const tall = await page.evaluate(() => document.documentElement.scrollHeight);
    const name = path === '/' ? 'home' : path.replace(/^\/|\/$|\.html$/g, '').replaceAll('/', '-');
    const piece = height * (size === 'zoom200' ? 2 : 1);
    for (let y = 0, i = 1; y < tall; y += piece, i += 1) {
      const clip = { x: 0, y, width, height: Math.min(piece, tall - y) };
      await page.screenshot({ path: join(out, `${state}${name}-${size}-${i}.png`), clip, fullPage: true });
    }
    await page.close();
  }
}

await mkdir(out, { recursive: true });
const browser = await chromium.launch({ channel: 'chrome' });
for (const [state, folder] of Object.entries(folders)) {
  const server = await serve(folder);
  const ready = state === 'everything on';
  const pages = (await pagesIn(folder)).filter(({ path }) => !ready || path === '/');
  for (const { path } of pages) await shoot(browser, server.origin, ready ? 'ready-' : '', path);
  server.close();
}
await browser.close();
