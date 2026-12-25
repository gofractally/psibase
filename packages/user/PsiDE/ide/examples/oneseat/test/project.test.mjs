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
  assert.equal(account, "oneseat");
  assert.equal(read("release/site/_csp").trim(), site["content-policy"]);
  assert.ok(JSON.parse(read("release/profile.json")).name);
});

import { attempt } from "../src/rules.mjs";

test("only the current guest can release a seat", () => {
  for (const [first, other] of [["Alice", "Bob"], ["Bob", "Alice"]]) {
    const { owner } = attempt(null, first, "reserve");
    assert.equal(owner, first);
    for (const guest of [first, other]) {
      assert.deepEqual(attempt(owner, guest, "reserve"), {
        owner, notice: "Already reserved",
      });
    }
    assert.deepEqual(attempt(owner, other, "cancel"), {
      owner, notice: "Only the holder can cancel",
    });
    assert.equal(attempt(owner, first, "cancel").owner, null);
    assert.equal(attempt(null, other, "reserve").owner, other);
    assert.equal(attempt(null, first, "cancel").owner, null);
  }
});
