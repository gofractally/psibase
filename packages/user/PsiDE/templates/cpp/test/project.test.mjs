import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = path => readFileSync(new URL("../" + path, import.meta.url), "utf8");

test("the HTML loads the configured entry", () => {
  const { entry } = JSON.parse(read("pside.json"));
  assert.ok(read(entry).trim());
  assert.ok(read("index.html").includes('src="/' + entry + '"'));
});

test("the site policy and account match the application", () => {
  const { account, site } = JSON.parse(read("release/psibase.json"));
  assert.equal(account, "__ACCOUNT__");
  assert.equal(read("release/site/_csp").trim(), site["content-policy"]);
  assert.ok(JSON.parse(read("release/profile.json")).name);
});

test("the web entry calls the C++ export and the CSP permits WebAssembly", () => {
  const { cpp, entry } = JSON.parse(read("pside.json"));
  const page = read(entry);
  const fn = read(cpp).match(/extern\s+"C"\s+unsigned\s+(\w+)\s*\(/);
  assert.ok(fn, "Declare an unsigned function with C linkage");
  assert.match(page, /import wasm from ["']pside:wasm["']/);
  assert.ok(page.includes("wasm." + fn[1] + "("));
  assert.match(read("release/site/_csp"), /script-src [^;]*'wasm-unsafe-eval'/);
});
