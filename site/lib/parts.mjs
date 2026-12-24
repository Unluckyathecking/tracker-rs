// The named pieces a page can ask for with {{name}}.
import { hero } from './hero.mjs';

const about = {
  browser: 'Nothing to install. For Chromebooks, and for school computers you cannot install things on.',
  Windows: 'A program you install once. It works without the internet.',
  macOS: 'The same program for a Mac.',
};

const row = (name, text, action) =>
  `<li><h3>${name}</h3><p>${text}</p><p class="action">${action}</p></li>`;

const soon = '<span class="soon">Being built</span>';

/** One row for each way to get the program, saying plainly which exist. */
function waysToGet({ browserApp, downloads }) {
  const browser = browserApp ? `<a class="button" href="${browserApp}">Open it in your browser</a>` : soon;
  const systems = Object.entries(downloads).map(([name, url]) =>
    row(name, about[name], url ? `<a class="button" href="${url}">Download for ${name}</a>` : soon),
  );
  return `<ul class="ways">${row('In your browser', about.browser, browser)}${systems.join('')}</ul>`;
}

export const parts = (site) => ({
  repository: site.settings.repository,
  browserApp: site.settings.browserApp ?? '',
  ways: waysToGet(site.settings),
  hero: hero(),
});
