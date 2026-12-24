// Facts for search engines. Only what is true today: the program is described
// as something you can get only once it can be got.

const program = 'Open Physics Tracker';

function application({ settings }) {
  const systems = Object.keys(settings.downloads).filter((name) => settings.downloads[name]);
  return {
    '@type': 'SoftwareApplication',
    name: program,
    applicationCategory: 'EducationalApplication',
    operatingSystem: [...(settings.browserApp ? ['Any, in a web browser'] : []), ...systems].join(', '),
    isAccessibleForFree: true,
    offers: { '@type': 'Offer', price: '0', priceCurrency: 'GBP' },
  };
}

const guide = (page, { siteUrl }) => ({
  '@context': 'https://schema.org',
  '@type': 'LearningResource',
  name: page.title,
  description: page.description,
  learningResourceType: 'Guide',
  educationalLevel: 'A level',
  inLanguage: 'en-GB',
  isAccessibleForFree: true,
  ...(siteUrl && { url: `${siteUrl}${page.path}` }),
});

export function structuredData(page, site, flags) {
  if (page.short) return guide(page, site);
  if (page.path !== '/') return null;
  const items = [
    { '@type': 'WebSite', name: program, inLanguage: 'en-GB', ...(site.siteUrl && { url: `${site.siteUrl}/` }) },
    {
      '@type': 'SoftwareSourceCode',
      name: program,
      codeRepository: site.settings.repository,
      programmingLanguage: 'Rust',
      license: 'https://opensource.org/license/mit',
    },
    ...(flags.ready ? [application(site)] : []),
  ];
  return { '@context': 'https://schema.org', '@graph': items };
}
