// Full compiler integration from a source checkout. Run after preparing the
// SDK with node prepare-network-rust.mjs. Optional --browser repeats the complete
// build in Chromium and compares every file, including generated schemas.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { home, serve } from "../host.mjs";
import { exportNetworkRustSources } from "../network-rust-source.mjs";
import { buildNetworkRust } from "../network-rust.mjs";
import { sha } from "../cargo-driver.mjs";

const args = process.argv.slice(2);
const checkBrowser = args.includes("--browser");
const profile = JSON.parse(
  await readFile(resolve(home, "sdk/cargo/network-rust.json"), "utf8"),
);
const projects = new Map(Object.entries(profile.apps));
const requested = args.filter((a) => a !== "--browser");
let server, browser;
const utf8 = (v) => new TextEncoder().encode(v);
const parse = (bytes) => JSON.parse(new TextDecoder().decode(bytes));

async function inBrowser(account, project) {
  const page = await browser.newPage();
  page.on("console", (msg) => console.log(account, "browser", msg.text()));
  try {
    // Same origin as the unsigned editor, without starting its UI.
    await page.goto("http://127.0.0.1:" + server.address().port + "/mark.svg");
    // Chrome limits synchronous Wasm instantiation on the main thread.
    // As in the editor, the compiler and macro host live in a module worker.
    await page.route("**/build-test.mjs", (route) =>
      route.fulfill({
        contentType: "text/javascript",
        body: `
      import { buildNetworkRust } from "/network-rust.mjs";
      import { sha } from "/cargo-driver.mjs";
      self.onmessage = async ({data:[account,project]}) => {
        try {
          const result = await buildNetworkRust(account,project,console.log);
          self.postMessage({files:await Promise.all([...result].map(async ([name,data]) => [name,await sha(data)]))});
        } catch(error) { self.postMessage({error: error.message + "\\n" + error.stack}); }
      };
      `,
      }),
    );
    return await page.evaluate(
      ([account, sources]) =>
        new Promise((resolve, reject) => {
          const worker = new Worker("/build-test.mjs", { type: "module" });
          worker.onmessage = ({ data }) =>
            data.error ? reject(Error(data.error)) : resolve(data.files);
          worker.onerror = (event) => reject(Error(event.message));
          const project = new Map(
            sources.map(([name, data]) => [
              name,
              Uint8Array.from(atob(data), (c) => c.charCodeAt(0)),
            ]),
          );
          worker.postMessage([account, project]);
        }),
      [
        account,
        [...project].map(([name, data]) => [
          name,
          Buffer.from(data).toString("base64"),
        ]),
      ],
    );
  } finally {
    await page.close();
  }
}

async function run(account) {
  const app = projects.get(account);
  assert(app, "Unknown app");
  const packagesDirectory = resolve(
    process.env.SRC || resolve(home, "../../../.."),
    "packages",
  );
  const root = join(packagesDirectory, app.path);
  const project = await exportNetworkRustSources(account, packagesDirectory);
  const bad = new Map(project);
  bad.set("client-plugin/api/schema.bin", utf8("replay"));
  await assert.rejects(buildNetworkRust(account, bad), /Unexpected Rust/);
  await assert.rejects(
    buildNetworkRust(account, project, () => {}, "other"),
    /retarget/,
  );
  const other = checkBrowser ? await inBrowser(account, project) : undefined;
  const outputs = await buildNetworkRust(account, project, (line) =>
    console.log(account, "cli", line),
  );
  const digests = await Promise.all(
    [...outputs].map(async ([name, data]) => [name, await sha(data)]),
  );
  if (checkBrowser) assert.deepEqual(other, digests);
  if (account === "auth-multi")
    assert(
      parse(outputs.get("schema/auth-multi.ui-events.json")).events.length,
    );
  if (app.live)
    for (const ext of ["bin", "graphql"]) {
      assert.deepEqual(
        Buffer.from(outputs.get("schema/live." + ext)),
        await readFile(join(root, "client-plugin/api/schema." + ext)),
      );
    }
  for (const role of account === "terms" ? ["service"] : ["service", "query"]) {
    const name = account + (role === "service" ? "" : "+1");
    const raw = parse(outputs.get("schema/" + name + ".json"));
    assert.equal(raw.service, name);
    assert.deepEqual(
      parse(outputs.get("server/" + role + ".schema.json")),
      raw,
    );
    assert(outputs.get("server/" + role + ".wasm").length);
  }
  if (account !== "terms")
    assert.match(
      new TextDecoder().decode(outputs.get("schema/schema.graphql")),
      /type Query\s*\{/,
    );
  if (account !== "terms")
    assert(WebAssembly.validate(outputs.get("client/client-plugin.wasm")));
  if (account !== "nft" && account !== "terms")
    assert(WebAssembly.validate(outputs.get("cli/cli.wasm")));
  console.log(account, digests);
}

try {
  if (checkBrowser) {
    const pw = createRequire(
      process.env.PLAYWRIGHT_CORE
        ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
        : import.meta.url,
    )("playwright-core");
    server = await serve({ port: 0 });
    browser = await pw.chromium.launch({ executablePath: process.env.CHROME });
  }
  for (const account of requested.length ? requested : projects.keys())
    await run(account);
} finally {
  await browser?.close();
  server?.close();
}
