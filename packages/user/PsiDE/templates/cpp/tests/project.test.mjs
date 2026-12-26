import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = path => readFileSync(new URL("../" + path, import.meta.url), "utf8");

test("the HTML loads the configured entry", () => {
  const { entry } = JSON.parse(read("pside.json"));
  assert.ok(read(entry).trim());
  assert.ok(read("ui/index.html").includes('src="/' + entry + '"'));
});

test("the site policy and account match the application", () => {
  const { account, site } = JSON.parse(read("psibase.json"));
  assert.equal(account, "__ACCOUNT__");
  assert.equal(read("ui/_csp").trim(), site["content-policy"]);
  assert.ok(JSON.parse(read("appstore/profile.json")).name);
});

test("the web entry calls the C++ export and the CSP permits WebAssembly", () => {
  const { cpp, entry } = JSON.parse(read("pside.json"));
  const page = read(entry);
  const fn = read(cpp).match(/extern\s+"C"\s+unsigned\s+(\w+)\s*\(/);
  assert.ok(fn, "Declare an unsigned function with C linkage");
  assert.match(page, /import wasm from ["']pside:wasm["']/);
  assert.ok(page.includes("wasm." + fn[1] + "("));
  assert.match(read("ui/_csp"), /script-src [^;]*'wasm-unsafe-eval'/);
});

test("each component has a named source and the Wasm artifact uses that source", () => {
  const { components, artifacts, entry, cpp } = JSON.parse(read("pside.json"));
  const module = components.find(c => c.role === "module");
  const ui = components.find(c => c.role === "ui");
  assert.equal(module.source, cpp);
  assert.equal(ui.source, entry);
  assert.equal(artifacts[0].source, module.source);
  for (const component of components) {
    assert.equal(component.account, "__ACCOUNT__");
    assert.ok(read(component.source).trim());
  }
});
