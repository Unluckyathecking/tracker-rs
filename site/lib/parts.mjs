// The named pieces a page can ask for with {{name}}.
import { courseTable, coursesFor } from './courses.mjs';
import { hero } from './hero.mjs';
import { setup } from './setups.mjs';
import { mini, sketches } from './sketches.mjs';

const about = {
  browser: 'Nothing to install. Some phone videos may not open in some browsers. <a href="/browser/">See what it can and can’t do</a>.',
  Windows: 'A program you install once. It works without the internet.',
  macOS: 'The same program for a Mac.',
};

const row = (name, text, action) =>
  `<li><h3>${name}</h3><p>${text}</p><p class="action">${action}</p></li>`;

/** For every list of filming advice. The facts themselves are on the page it links to. */
const tryClip =
  '<li><strong>Try a short clip first.</strong> If you will use the browser version, check that a clip from your phone opens in it before you film the experiment. <a href="/browser/#hevc">What to do if it does not</a>.</li>';

const soon = '<span class="soon">Being built</span>';

/** One row for each way to get the program, saying plainly which exist. */
function waysToGet({ browserApp, downloads }) {
  const browser = browserApp ? `<a class="button" href="${browserApp}">Open it in your browser</a>` : soon;
  const systems = Object.entries(downloads).map(([name, url]) =>
    row(name, about[name], url ? `<a class="button" href="${url}">Download for ${name}</a>` : soon),
  );
  return `<ul class="ways">${row('In your browser', about.browser, browser)}${systems.join('')}</ul>`;
}

const list = new Intl.ListFormat('en-GB');

/** What the pages in words say about each version, true at every stage. */
function versions({ browserApp, downloads }) {
  const names = Object.keys(downloads);
  const [out, coming] = [names.filter((name) => downloads[name]), names.filter((name) => !downloads[name])];
  const planned = browserApp || out.length ? ' (planned)' : ''; // else the column's heading says it
  return {
    installs: names.map((name) => name + (downloads[name] ? '' : planned)).join(', '),
    inBrowser: browserApp || !planned ? 'Yes' : 'Planned',
    toInstall: [
      out.length && `There is a version to install on ${list.format(out)}.`,
      coming.length && `There will be a version to install on ${list.format(coming)}.`,
    ]
      .filter(Boolean)
      .join(' '),
  };
}

/** The guides in order, each with the last part of its address. */
const guidesIn = (pages) =>
  pages
    .filter((page) => page.short)
    .sort((a, b) => a.order - b.order)
    .map((page) => ({ ...page, slug: page.path.split('/').at(-2) }));

/** `level` keeps the headings in step with the page they sit on. */
const guideList = (guides, level) =>
  `<ul class="guides">${guides
    .map(({ slug, path, short, what }) => `<li>${mini(slug)}<div><h${level}><a href="${path}">${short}</a></h${level}><p>${what}</p></div></li>`)
    .join('')}</ul>`;

/** Links to the page's own sections, taken from its headings. */
function contents({ body }) {
  const links = [...body.matchAll(/<h2 id="([^"]+)">([^<]+)<\/h2>/g)].map(
    ([, id, name]) => `<li><a href="#${id}">${name}</a></li>`,
  );
  return `<nav class="contents" aria-labelledby="contents"><h2 id="contents">On this page</h2><ol>${links.join('')}</ol></nav>`;
}

function guideParts(page, guides) {
  const place = guides.findIndex(({ path }) => path === page.path);
  if (place < 0) return {};
  const { slug } = guides[place];
  const next = guides[(place + 1) % guides.length];
  return {
    contents: contents(page),
    setup: setup(slug),
    sketch: sketches[slug](),
    courses: coursesFor(slug),
    next: `<p class="next">Next guide: <a href="${next.path}">${next.short}</a></p>`,
  };
}

export function parts(site, page) {
  const guides = guidesIn(site.pages);
  return {
    repository: site.settings.repository,
    browserApp: site.settings.browserApp ?? '',
    ways: waysToGet(site.settings),
    ...versions(site.settings),
    hero: hero(),
    tryClip,
    guides: guideList(guides, page.path === '/' ? 3 : 2),
    courseTable: courseTable(guides),
    ...guideParts(page, guides),
  };
}
