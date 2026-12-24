// Runs a page in a browser installed on this computer, through the WebDriver
// protocol every browser speaks, and waits for what the page has to say.

import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { createReadStream } from "node:fs";
import { stat } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
import { setTimeout as wait } from "node:timers/promises";

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };

const folder = (name) => process.env[name] ?? "";
const headless = (kind) => ({ [kind]: { args: ["--headless=new", "--no-sandbox"] } });
const BROWSERS = {
  chrome: {
    driver: join(folder("CHROMEWEBDRIVER"), "chromedriver"),
    ask: { browserName: "chrome", ...headless("goog:chromeOptions") },
  },
  edge: {
    driver: join(folder("EDGEWEBDRIVER"), "msedgedriver"),
    ask: { browserName: "MicrosoftEdge", ...headless("ms:edgeOptions") },
  },
  firefox: {
    driver: join(folder("GECKOWEBDRIVER"), "geckodriver"),
    ask: { browserName: "firefox", "moz:firefoxOptions": { args: ["-headless"] } },
  },
  safari: { driver: "safaridriver", ask: { browserName: "safari" } },
};

/** Serve a folder to this computer only. */
async function serve(root) {
  const server = createServer(async (request, response) => {
    const path = normalize(decodeURIComponent(new URL(request.url, "http://x").pathname));
    const file = join(root, path);
    const found = await stat(file).catch(() => null);
    if (!found?.isFile()) return response.writeHead(404).end();
    const type = TYPES[extname(file)] ?? "application/octet-stream";
    response.writeHead(200, { "content-type": type, "content-length": found.size });
    createReadStream(file).pipe(response);
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return server;
}

async function call(base, method, path, body) {
  const response = await fetch(base + path, {
    method,
    headers: { "content-type": "application/json" },
    body: body && JSON.stringify(body),
  });
  const { value } = await response.json();
  if (!response.ok) throw new Error(`${method} ${path}: ${value.error} ${value.message}`);
  return value;
}

/** Wait until the driver answers. */
async function ready(base, driver) {
  for (let tries = 0; tries < 100; tries++) {
    if (driver.exitCode !== null) throw new Error(`The driver ended with ${driver.exitCode}`);
    const status = await call(base, "GET", "/status").catch(() => null);
    if (status?.ready) return;
    await wait(200);
  }
  throw new Error("The driver never became ready");
}

/** Open `page` from `root` and return the page's `window.result` once it is set. */
export async function run(name, root, page, seconds) {
  const { driver: program, ask } = BROWSERS[name];
  const server = await serve(root);
  const port = 4600 + Math.floor(Math.random() * 300);
  // safaridriver wants two words here, the others accept or insist on one.
  const listen = name === "safari" ? ["--port", String(port)] : [`--port=${port}`];
  const driver = spawn(program, listen, { stdio: ["ignore", "inherit", "inherit"] });
  driver.on("error", (why) => console.error(String(why)));
  const base = `http://127.0.0.1:${port}`;
  let session;
  try {
    await ready(base, driver);
    // The page works for minutes, which must not count as loading.
    const alwaysMatch = { ...ask, pageLoadStrategy: "none" };
    const made = await call(base, "POST", "/session", { capabilities: { alwaysMatch } });
    session = `/session/${made.sessionId}`;
    const version = `${made.capabilities.browserName} ${made.capabilities.browserVersion}`;
    await call(base, "POST", `${session}/url`, {
      url: `http://127.0.0.1:${server.address().port}/${page}`,
    });
    for (let tries = 0; tries < seconds; tries++) {
      const script = { script: "return window.result ?? null", args: [] };
      const result = await call(base, "POST", `${session}/execute/sync`, script);
      if (result) return { version, result };
      await wait(1000);
    }
    throw new Error(`The page said nothing within ${seconds} seconds`);
  } finally {
    if (session) await call(base, "DELETE", session).catch(() => {});
    driver.kill();
    server.close();
  }
}
