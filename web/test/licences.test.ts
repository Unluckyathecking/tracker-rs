// Which packages may be shipped, on made-up ones.

import assert from "node:assert/strict";
import { test } from "node:test";
import { type Package, folders, problems } from "./licences.js";

const MIT = "MIT License\n\nCopyright (c) 2026 Someone\n\nPermission is hereby granted, free of charge, to anyone";
const MPL = "Mozilla Public License Version 2.0\n====\n\n1. Definitions";
const small: Package = { name: "small", version: "1.2.3", licence: "MIT", text: MIT };
const indented = (text: string) => text.replace(/^/gm, "    ");
const notices = `| small | 1.2.3 | MIT | In the page. Does little. |\n\n${indented(MIT)}\n`;

test("a package whose licence is allowed and shown may be shipped", () => {
  assert.deepEqual(problems(small, notices), []);
});

test("a package with another licence may not", () => {
  for (const licence of ["GPL-3.0", "AGPL-3.0-only", "LGPL-2.1", "MPL-2.0", "MIT OR GPL-3.0", "undefined"]) {
    assert.match(problems({ ...small, licence }, notices).join(), /small is under .* not on the list/);
  }
});

test("a package must be shown as it is", () => {
  const found = (changed: Partial<Package>) => problems({ ...small, ...changed }, notices).join();
  assert.match(found({ version: "1.2.4" }), /small 1\.2\.4 \(MIT\) is not in the table/);
  assert.match(found({ text: MIT.replace("Someone", "Another") }), /lacks the licence file of small/);
  assert.match(found({ text: "" }), /lacks the licence file of small/);
  assert.match(found({ text: "GNU GENERAL PUBLIC LICENSE" }), /says MIT, but its licence file does not/);
});

test("mediabunny also needs a link to its source", () => {
  const library = { name: "mediabunny", version: "1.0.0", licence: "MPL-2.0", text: MPL };
  const shown = `| mediabunny | 1.0.0 | MPL-2.0 | In the page. |\n${indented(MPL)}\n`;
  assert.match(problems(library, shown).join(), /does not say where the source of mediabunny 1\.0\.0 is/);
  assert.deepEqual(problems(library, `${shown}<https://registry.npmjs.org/mediabunny/-/mediabunny-1.0.0.tgz>`), []);
});

test("only packages with something in the page count, each once", () => {
  const inputs = {
    "src/clip.ts": { bytesInOutput: 9 },
    "node_modules/small/a.js": { bytesInOutput: 5 },
    "node_modules/small/b.js": { bytesInOutput: 5 },
    "node_modules/unused/a.js": { bytesInOutput: 0 },
    "node_modules/small/node_modules/@group/inner/lib/a.js": { bytesInOutput: 1 },
  };
  assert.deepEqual(folders({ outputs: { "out/clip.js": { inputs } } }), [
    "node_modules/small",
    "node_modules/small/node_modules/@group/inner",
  ]);
});
