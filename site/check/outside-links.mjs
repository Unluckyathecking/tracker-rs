// Lists links to other sites that no longer work. It warns instead of failing,
// because someone else's site being down is not a fault in ours.
import { folders, pagesIn } from './site.mjs';

const sources = new Map();
for (const { path, html } of await pagesIn(folders['as it is now'])) {
  for (const [, link] of html.matchAll(/<a[^>]* href="(https:[^"]+)"/g)) {
    const address = link.replaceAll('&amp;', '&');
    sources.set(address, [...(sources.get(address) ?? []), path]);
  }
}

async function problemWith(link) {
  try {
    const response = await fetch(link, {
      headers: { 'User-Agent': 'Mozilla/5.0 (link check)' },
      signal: AbortSignal.timeout(30_000),
    });
    await response.body?.cancel();
    if (!response.ok) return `answered ${response.status}`;
    // Some sites answer 200 for a missing page and send you to an error page.
    if (/404/.test(new URL(response.url).pathname)) return `led to ${response.url}`;
    const wantsPdf = new URL(link).pathname.toLowerCase().endsWith('.pdf');
    const isPdf = response.headers.get('content-type')?.includes('pdf');
    return wantsPdf && !isPdf ? 'is no longer a PDF' : null;
  } catch (error) {
    return `did not answer (${error.name})`;
  }
}

const checked = await Promise.all([...sources].map(async ([link, on]) => [link, on, await problemWith(link)]));
for (const [link, on, problem] of checked) {
  console.log(problem ? `::warning title=Outside link::${link} ${problem}, on ${on.join(' ')}` : `works: ${link}`);
}
