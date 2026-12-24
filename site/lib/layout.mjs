// What every page shares: head, header and footer.
import { structuredData } from './structured.mjs';

const escape = (text) =>
  text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');

const isCurrent = (link, page) =>
  link.path === page.path ? ' aria-current="page"' : page.path.startsWith(link.path) ? ' aria-current="true"' : '';

function navigation(page, pages) {
  const links = pages
    .filter((link) => link.nav)
    .sort((a, b) => a.order - b.order)
    .map((link) => `<li><a href="${link.path}"${isCurrent(link, page)}>${link.nav}</a></li>`);
  return `<nav aria-label="Main"><ul>${links.join('')}</ul></nav>`;
}

const mark = `<svg viewBox="0 0 20 34" width="20" height="34" aria-hidden="true" focusable="false"><g fill="#8fd0f5"><circle cx="10" cy="2.5" r="2.5"/><circle cx="10" cy="10" r="2.5"/></g><circle cx="10" cy="26" r="7" fill="#f2a93b"/></svg>`;

export function layout(page, site, flags) {
  const home = page.path === '/';
  const title = home ? page.title : `${page.title} | Open Physics Tracker`;
  const canonical =
    site.siteUrl && page.path !== '/404.html'
      ? `<link rel="canonical" href="${site.siteUrl}${page.path}">\n`
      : '';
  const data = structuredData(page, site, flags);
  return `<!doctype html>
<html lang="en-GB">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escape(title)}</title>
<meta name="description" content="${escape(page.description)}">
<meta name="color-scheme" content="light dark">
${canonical}<link rel="icon" href="/icon.svg" type="image/svg+xml">
<link rel="stylesheet" href="/style.css">
<link rel="stylesheet" href="/guides.css">
<link rel="stylesheet" href="/drawings.css">
${data ? `<script type="application/ld+json">${JSON.stringify(data).replaceAll('<', '\\u003c')}</script>\n` : ''}</head>
<body>
<a class="skip" href="#main">Skip to the main content</a>
<header class="bar"><div class="wrap">
<a class="name" href="/"${home ? ' aria-current="page"' : ''}>${mark}<span>Open Physics Tracker</span></a>
${navigation(page, site.pages)}
</div></header>
<main id="main" tabindex="-1">
${page.body.trim()}
</main>
<footer><div class="wrap">
<p>Not connected with Open Source Physics or its Tracker program.</p>
<ul>
<li><a href="/privacy/">Privacy</a></li>
<li><a href="/source/">Source code</a></li>
</ul>
</div></footer>
</body>
</html>
`;
}
