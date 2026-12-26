// Full compiler integration from a source checkout. Run after preparing the
// SDK with node prepare-app-rust.mjs. Optional --browser repeats the complete
// build in Chromium and compares every file, including generated schemas.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { home, readTree, serve } from "../host.mjs";
import { buildAppRust } from "../app-rust.mjs";
import { sha } from "../cargo-driver.mjs";
import { createRuntime } from "../chain-runtime.mjs";
import { createRuntime as createKit } from "../sdk/test-chain.mjs";

const args = process.argv.slice(2);
const checkBrowser = args.includes("--browser");
const projects = new Map([
  ["git", "Git"],
  ["github", "Github"],
  ["pside", "PsiDE"],
]);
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
      import { buildAppRust } from "/app-rust.mjs";
      import { sha } from "/cargo-driver.mjs";
      self.onmessage = async ({data:[account,project]}) => {
        try {
          const result = await buildAppRust(account,project,console.log);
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
  assert(projects.has(account), "Expected git, github or pside");
  const root = resolve(home, "../..", projects.get(account));
  const project = new Map();
  const dirs =
    account === "git"
      ? ["service", "query-service", "client-plugin"]
      : account === "github"
        ? ["client-plugin"]
        : ["client-plugin", "cli-view", "templates", "test-chain"];
  for (const dir of dirs)
    for (const [name, data] of await readTree(join(root, dir)))
      if (!name.startsWith("kit/") && !name.startsWith("tests/"))
        project.set(dir + "/" + name, data);
  if (account === "pside")
    project.set(
      "starter_names.rs",
      await readFile(join(root, "starter_names.rs")),
    );

  const invalid = new Map(project);
  invalid.set("client-plugin/Cargo.toml", utf8("[package]\nname = 'other'"));
  await assert.rejects(buildAppRust(account, invalid), /changed client-plugin/);
  for (const file of [
    "client-plugin/lib.rlib",
    "service/x.wasm",
    "test-chain/kit/a.z",
    "cli-view/build.rs",
  ]) {
    await assert.rejects(
      buildAppRust(account, new Map([[file, utf8("invalid")]])),
      /Unexpected Rust build input/,
    );
  }
  const other = checkBrowser ? await inBrowser(account, project) : undefined;
  const outputs = await buildAppRust(account, project, (msg) =>
    console.log(account, "cli", msg),
  );
  const digests = await Promise.all(
    [...outputs].map(async ([p, b]) => [p, await sha(b)]),
  );
  if (checkBrowser) assert.deepEqual(other, digests);
  const plugin = await WebAssembly.compile(
    outputs.get("client/client-plugin.wasm"),
  );
  const exports = WebAssembly.Module.exports(plugin).map((e) => e.name);
  for (const name of ["alloc", "contract", "deliver", "schema"])
    assert(exports.includes(name));
  if (account === "git") {
    for (const [name, role] of [
      ["git", "service"],
      ["git+1", "query"],
    ]) {
      const schema = parse(outputs.get("schema/" + name + ".json"));
      assert.equal(schema.service, name);
      assert.deepEqual(
        parse(outputs.get("server/" + role + ".schema.json")),
        schema,
      );
      assert(outputs.get("server/" + role + ".wasm")?.length);
    }
    assert.match(
      new TextDecoder().decode(outputs.get("schema/schema.graphql")),
      /type Query\s*\{/,
    );
  }
  if (account === "pside") {
    assert(WebAssembly.validate(outputs.get("cli/cli.wasm")));
    for (const [factory, observer] of [
      [createRuntime, undefined],
      [createRuntime, () => {}],
      [createKit, undefined],
    ]) {
      const run = await factory(
        (name) => outputs.get("site/sdk/" + name),
        observer,
      );
      const report = run("chain_test");
      assert(
        !report.error && report.results.length,
        JSON.stringify(report).slice(0, 160),
      );
    }
  }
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
