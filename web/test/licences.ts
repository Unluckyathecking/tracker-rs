// Whether each package in the built page has a licence that lets us ship it, and has it
// in LICENCES.md: `node test/licences.ts build.json`, with what esbuild says it built.

import { readFileSync, readdirSync } from "node:fs";

/** Licences a package may have, and words that its own copy of each must hold. */
const ALLOWED: Record<string, RegExp> = {
  MIT: /Permission is hereby granted, free of charge/,
  ISC: /Permission to use, copy, modify, and(\/or)? distribute this software/,
  "Apache-2.0": /Apache License Version 2\.0/,
  "BSD-2-Clause": /Redistribution and use in source and binary forms/,
  "BSD-3-Clause": /Redistribution and use in source and binary forms/,
  "0BSD": /Permission to use, copy, modify, and\/or distribute this software/,
};
/** Allowed for these alone, as long as they are used unchanged and we say where their
 * source is. `npm ci` checks that they are as published. */
const SOURCE_TOO: Record<string, RegExp> = { mediabunny: /^Mozilla Public License Version 2\.0/ };

export interface Package {
  name: string;
  version: string;
  /** What it says its licence is. */
  licence: string;
  /** Its own copy of that licence. */
  text: string;
}

interface Built {
  outputs: Record<string, { inputs: Record<string, { bytesInOutput: number }> }>;
}

const flat = (text: string) => text.replace(/\s+/g, " ").trim();

/** Folders of the packages that something in the page comes from. */
export function folders({ outputs }: Built): string[] {
  const files = Object.values(outputs).flatMap(({ inputs }) =>
    Object.keys(inputs).filter((file) => inputs[file]!.bytesInOutput > 0),
  );
  const found = files.map((file) => /^.*node_modules\/(@[^/]+\/)?[^/]+/.exec(file)?.[0]);
  return [...new Set(found.filter((folder) => folder !== undefined))].sort();
}

/** What stops a package from being shipped with these notices. */
export function problems({ name, version, licence, text }: Package, notices: string): string[] {
  const source = licence === "MPL-2.0" ? SOURCE_TOO[name] : undefined;
  const words = source ?? ALLOWED[licence];
  if (!words) return [`${name} is under ${licence}, which is not on the list of those allowed`];
  const found: string[] = [];
  if (!words.test(flat(text))) found.push(`${name} says ${licence}, but its licence file does not`);
  if (!notices.includes(`| ${name} | ${version} | ${licence} | In the page.`)) {
    found.push(`${name} ${version} (${licence}) is not in the table in LICENCES.md`);
  }
  if (!text.trim() || !flat(notices).includes(flat(text))) {
    found.push(`LICENCES.md lacks the licence file of ${name}`);
  }
  if (source && !notices.includes(`/${name}-${version}.tgz`)) {
    found.push(`LICENCES.md does not say where the source of ${name} ${version} is`);
  }
  return found;
}

function read(folder: string): Package {
  const { name, version, license } = JSON.parse(readFileSync(`${folder}/package.json`, "utf8"));
  const file = readdirSync(folder).find((name) => /^licen[cs]e/i.test(name));
  const text = file ? readFileSync(`${folder}/${file}`, "utf8") : "";
  return { name, version, licence: String(license), text };
}

if (process.argv[1]?.endsWith("licences.ts")) {
  const packages = folders(JSON.parse(readFileSync(process.argv[2]!, "utf8"))).map(read);
  const notices = readFileSync("LICENCES.md", "utf8");
  for (const { name, version, licence } of packages) console.log(`${name} ${version}: ${licence}`);
  const found = packages.flatMap((each) => problems(each, notices));
  if (packages.length === 0) found.push("No packages found, so nothing was checked");
  for (const problem of found) console.error(problem);
  process.exitCode = found.length > 0 ? 1 : 0;
}
