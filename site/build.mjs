// Puts the site together: every file in pages/ becomes one page in dist/.
import { cp, mkdir, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { layout } from './lib/layout.mjs';
import { parts } from './lib/parts.mjs';
import { fill, readPage } from './lib/template.mjs';

const here = dirname(fileURLToPath(import.meta.url));

/** Checks the settings, because a mistyped address would be a dead button. */
export function checkSettings(settings) {
  const addresses = {
    siteUrl: settings.siteUrl,
    browserApp: settings.browserApp,
    ...settings.downloads,
  };
  for (const [name, value] of Object.entries(addresses)) {
    if (value !== null && !/^https:\/\/[^\s"<>]+$/.test(value)) {
      throw new Error(`settings.json: ${name} must be null or an https address`);
    }
  }
  return settings;
}

/** The address a page is served at, from its place in pages/. */
const address = (file) =>
  file === '404.html' ? '/404.html' : `/${file.replace(/(index)?\.html$/, '')}`.replace(/([^/])$/, '$1/');

async function readPages() {
  const folder = join(here, 'pages');
  const files = (await readdir(folder, { recursive: true })).filter((file) => file.endsWith('.html'));
  const pages = files.map(async (file) => {
    const name = file.replaceAll('\\', '/');
    return { path: address(name), ...readPage(await readFile(join(folder, file), 'utf8'), name) };
  });
  return (await Promise.all(pages)).sort((a, b) => a.path.localeCompare(b.path));
}

const siteMap = (pages, siteUrl) =>
  `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${pages.map((page) => `<url><loc>${siteUrl}${page.path}</loc></url>`).join('\n')}
</urlset>
`;

/** Keeps a number and its unit on one line. */
const joinUnits = (html) => html.replace(/(\d) (m|cm|%)(?=[\s.,<])/g, '$1\u00a0$2');

/** Builds the site into `out` and returns its pages. */
export async function build({ settings, out, siteUrl = settings.siteUrl }) {
  checkSettings(settings);
  const root = siteUrl?.replace(/\/$/, '') ?? null;
  const pages = await readPages();
  const site = { settings, pages, siteUrl: root };
  const flags = {
    browser: settings.browserApp !== null,
    downloads: Object.values(settings.downloads).some((address) => address !== null),
  };
  flags.ready = flags.browser || flags.downloads;
  flags.complete = flags.browser && Object.values(settings.downloads).every((address) => address !== null);

  await rm(out, { recursive: true, force: true });
  await cp(join(here, 'static'), out, { recursive: true });
  for (const page of pages) {
    const values = parts(site, page);
    const filled = {
      ...page,
      title: fill(page.title, flags, values),
      description: fill(page.description, flags, values),
      body: joinUnits(fill(page.body, flags, values)),
    };
    const file = join(out, page.path.endsWith('/') ? `${page.path}index.html` : page.path);
    await mkdir(dirname(file), { recursive: true });
    await writeFile(file, layout(filled, site, flags));
  }
  const listed = pages.filter((page) => page.path !== '/404.html');
  if (root) await writeFile(join(out, 'sitemap.xml'), siteMap(listed, root));
  await writeFile(
    join(out, 'robots.txt'),
    `User-agent: *\nAllow: /\n${root ? `Sitemap: ${root}/sitemap.xml\n` : ''}`,
  );
  return pages;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [settingsFile = join(here, 'settings.json'), out = join(here, 'dist')] = process.argv.slice(2);
  const settings = JSON.parse(await readFile(settingsFile, 'utf8'));
  // Vercel gives the name without https://.
  const vercel = process.env.VERCEL_PROJECT_PRODUCTION_URL;
  const siteUrl = settings.siteUrl ?? (vercel ? `https://${vercel}` : null);
  const pages = await build({ settings, out, siteUrl });
  console.log(`${pages.length} pages in ${out}${siteUrl ? '' : ', with no site map because siteUrl is not set'}`);
}
