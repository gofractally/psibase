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
