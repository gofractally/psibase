import test from "node:test";
import assert from "node:assert/strict";
import { demo, makePrompt, propose, source } from "../ai-core.mjs";
const data = (s) => new TextEncoder().encode(s),
  path = "src/main.tsx",
  selected = new Set([path]);
const original = new Map([
  [path, data("alpha beta gamma alpha")],
  ["src/style.css", data("button { color: blue; }")],
  ["test/ui.json", data("ORACLE")],
  ["pside.lock", data("LOCK")],
]);
const reply = (...edits) => JSON.stringify({ message: "Review this.", edits });
const edit = (find, replace) => ({ path, find, replace });
test("only selected code and reviewed recent turns enter context", () => {
  const p = makePrompt(original, selected, "test", [
    { role: "diagnostic", text: "error 123" },
  ]);
  assert.ok(p.includes("error 123") && p.includes("alpha beta"));
  assert.doesNotMatch(p, /ORACLE|LOCK|color: blue/);
  assert.throws(() => makePrompt(original, new Set(), "ask"));
  assert.throws(() =>
    makePrompt(original, selected, "password = 'hidden-secret'"),
  );
  assert.throws(() => makePrompt(original, selected, "a".repeat(4097)));
});
test("focused edits keep Home's frame guidance on device and in chat", () => {
  for (const onDevice of [true, false]) {
    const prompt = makePrompt(original, selected, "Add a button", [], onDevice);
    assert.match(prompt.split("\n")[0], /Home iframe.*app icon.*signed-in Psibase account/);
  }
});
test("policies are enforced apart from model instructions", () => {
  for (const forbidden of [
    "src/../secret.ts",
    "services/.env.rs",
    "services/tests.rs",
    "client/key.rs",
    "ui/generated/script.ts",
    "test/ui.json",
    "sdk/runtime.mjs",
    "src/spec/thing.mjs",
    "pside.json",
    "release/src/app.js",
    "src/build.rs",
    "src/private-key.ts",
  ]) {
    const m = new Map([[forbidden, data("abc")]]);
    assert.equal(source(forbidden, m.get(forbidden)), undefined);
    assert.throws(() =>
      propose(
        m,
        new Set([forbidden]),
        reply({ path: forbidden, find: "abc", replace: "xyz" }),
      ),
    );
  }
  for (const key of [
    "services/concert.cpp",
    "services/concert.rs",
    "client/book.rs",
    "ui/queries/user.graphql",
    "src/theme.css",
  ])
    assert.equal(source(key, data("sample")), "sample");
  assert.equal(
    source(path, data("const password = 'secret-token-123'")),
    undefined,
  );
  assert.throws(() =>
    propose(
      original,
      selected,
      reply({ path: "src/style.css", find: "blue", replace: "red" }),
    ),
  );
  assert.throws(() =>
    propose(
      original,
      selected,
      JSON.stringify({ edits: [], message: "ok", deploy: true }),
    ),
  );
});
test("all edits must be exact, unique and disjoint", () => {
  for (const v of [
    reply(edit("alpha", "blue")),
    reply(edit("non-existing", "blue")),
    reply(edit("beta", "x"), edit("beta gamma", "y")),
    reply({ path, find: "beta", replace: "x", run: true }),
  ])
    assert.throws(() => propose(original, selected, v));
  const { draft } = propose(
    original,
    selected,
    reply(edit("gamma", "long changed"), edit("beta", "x")),
  );
  assert.equal(
    new TextDecoder().decode(draft.get(path)),
    "alpha x long changed alpha",
  );
  assert.equal(
    new TextDecoder().decode(original.get(path)),
    "alpha beta gamma alpha",
  );
});
test("sample makes a scoped draft, leaving tests unchanged", () => {
  const set = new Set(["src/style.css"]);
  const { draft } = propose(original, set, demo(original, set));
  assert.equal(draft.get("test/ui.json"), original.get("test/ui.json"));
  assert.match(
    new TextDecoder().decode(draft.get("src/style.css")),
    /:focus-visible/,
  );
});
