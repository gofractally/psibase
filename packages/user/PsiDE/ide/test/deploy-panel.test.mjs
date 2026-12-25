import test from "node:test";
import assert from "node:assert/strict";
import { resolve } from "node:path";
import { readTree, home } from "../host.mjs";
import { createProject } from "../project.mjs";
import { addressLocked, rebindProject } from "../deploy-panel.mjs";
import { checkComponents, sourceLayout } from "../layout.mjs";
import { withSource } from "../verify.mjs";
const parse = (files, path) =>
  JSON.parse(new TextDecoder().decode(files.get(path)));

for (const language of ["rust", "cpp", "react"])
  test(
    "Rebinding a " + language + " site changes only editable account metadata",
    async () => {
      const files = await createProject("planner", language);
      const original = new Map(files);
      const published = sourceLayout(files).get("release/psibase.json");
      const build = {
        account: "planner",
        files: withSource(files, new Map([["psibase.json", published]])),
      };
      assert.equal(addressLocked(build), false);
      assert.throws(() => rebindProject(files, build, "bad+1"), /primary app/);
      assert.deepEqual(files, original);
      const changes = rebindProject(files, build, "second-app");
      assert.deepEqual(
        changes,
        language === "react"
          ? ["release/psibase.json"]
          : ["psibase.json", "pside.json"],
      );
      assert.equal(
        parse(sourceLayout(files), "release/psibase.json").account,
        "second-app",
      );
      checkComponents(files, parse(files, "pside.json"), "second-app");
      for (const [path, data] of original) {
        if (!changes.includes(path)) assert.deepEqual(files.get(path), data);
        assert.deepEqual(build.files.get("source/" + path), data);
      }
      assert.throws(
        () => rebindProject(files, build, "third-app"),
        /source changed/,
      );
    },
  );
test("Tickets cannot be rebound from the deployment panel", async () => {
  const files = await readTree(resolve(home, "examples/tickets"));
  const original = new Map(files);
  const build = {
    account: "tickets",
    files: withSource(
      files,
      new Map([
        ["psibase.json", files.get("psibase.json")],
        ["server/tickets.wasm", new Uint8Array()],
      ]),
    ),
  };
  assert.equal(addressLocked(build), true);
  assert.throws(
    () => rebindProject(files, build, "second-app"),
    /account-specific/,
  );
  assert.deepEqual(files, original);
});
