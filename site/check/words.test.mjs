// The site quotes what the browser version says when it cannot open a clip.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { folders, pagesIn } from './site.mjs';

for (const [state, folder] of Object.entries(folders)) {
  test(`the page of limits quotes the browser version word for word (${state})`, async () => {
    const { cannotPlay } = await import('../../web/src/words.ts');
    const page = (await pagesIn(folder)).find(({ path }) => path === '/browser/');
    const quoted = /you will see this message:<\/p>\s*<p class="note">([^<]+)<\/p>/.exec(page.html)?.[1];
    assert.equal(quoted, cannotPlay('hevc').message);
  });
}
