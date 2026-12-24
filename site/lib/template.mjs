// The whole template language: {{name}}, and {{if flag}}...{{else}}...{{end}}.

/** Splits a page into the `key: value` lines of its first comment and its body. */
export function readPage(source, file) {
  const text = source.replaceAll('\r\n', '\n'); // as git writes it on Windows
  const match = /^<!--\n([\s\S]*?)\n-->\n/.exec(text);
  if (!match) throw new Error(`${file}: the page must start with a comment holding its title`);
  const details = Object.fromEntries(
    match[1].split('\n').map((line) => {
      const colon = line.indexOf(':');
      return [line.slice(0, colon).trim(), line.slice(colon + 1).trim()];
    }),
  );
  for (const key of ['title', 'description']) {
    if (!details[key]) throw new Error(`${file}: the page has no ${key}`);
  }
  return { ...details, body: text.slice(match[0].length) };
}

// A condition with no other condition inside it.
const innermost = /\{\{if (\w+)\}\}((?:(?!\{\{(?:if |end\}\}))[\s\S])*)\{\{end\}\}/g;

function choose(text, flags) {
  const chosen = text.replace(innermost, (_, flag, inside) => {
    if (!(flag in flags)) throw new Error(`unknown condition: ${flag}`);
    const [yes, no = ''] = inside.split('{{else}}');
    return flags[flag] ? yes : no;
  });
  return chosen === text ? text : choose(chosen, flags);
}

/** Keeps the branches that apply, then puts in the named values. */
export const fill = (text, flags, values) =>
  choose(text, flags).replace(/\{\{([^}]+)\}\}/g, (_, name) => {
    if (!(name in values)) throw new Error(`unknown name: ${name}`);
    return values[name];
  });
