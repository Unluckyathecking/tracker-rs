# Website

Plain HTML and CSS, put together by a small generator with no dependencies. The pages run no JavaScript.

```
node build.mjs
```

writes the site to `dist/`. Each file in `pages/` becomes one page. Its first comment holds the title and description, and `{{name}}` stands for something in `lib/`.

A page whose comment has a `short` name is a practical guide. It appears in the lists of guides, and takes its drawing, sketch graphs and course list from `lib/setups.mjs`, `lib/sketches.mjs` and `lib/courses.mjs`. Check `lib/courses.mjs` against the exam boards' own documents each summer.

## Switching on the program

`settings.json` holds everything that changes when the program is ready:

| Setting | Meaning |
| --- | --- |
| `browserApp` | `https` address of the browser version, or `null` while there is none |
| `downloads` | `https` address of each download, or `null` |
| `siteUrl` | public address of this site, such as `https://example.org` |

While a download is `null`, the pages say it is still being built. While `browserApp` is `null`, they do not mention a browser version at all, and a test checks that. Search engines need `siteUrl` for the site map. If it is `null`, the build uses the address Vercel gives the project, and leaves out the site map if there is none.

## Deploying

On Vercel, set the project's root directory to `site`. `vercel.json` does the rest.

## Checks

`.github/workflows/site.yml` builds the site twice, as it is now and with everything switched on. It checks the HTML, links, accessibility and size of both, and saves screenshots. The tools are in `check/`.
