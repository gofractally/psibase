import test from "node:test";
import assert from "node:assert/strict";
import { resolve } from "node:path";
import { readTree, home } from "../host.mjs";
import { createProject } from "../project.mjs";
import { embedSchemas } from "../schema.mjs";
import {
  applicationGroups,
  binaryDetails,
  projectInfo,
  selectImplementation,
} from "../app-view.mjs";
const enc = (text) => new TextEncoder().encode(text);
const ticketFiles = () => readTree(resolve(home, "examples/tickets"));

function groupsFor(files, outputs) {
  const groups = new Map(applicationGroups(files, outputs));
  const editable = [...groups.values()]
    .flat()
    .filter((row) => row.path && !row.generated);
  assert.deepEqual(
    editable.map((row) => row.path).sort(),
    [...files.keys()].sort(),
  );
  return groups;
}

test("Both Tickets ledgers use the same editable project and shared components", async () => {
  const files = await ticketFiles();
  const original = new Map(files);
  const groups = groupsFor(files);
  assert.deepEqual([...groups.keys()].slice(0, 9), [
    "Services",
    "Client",
    "User Interface",
    "Tests",
    "App Store",
    "Generated",
    "Dependencies",
    "Pinned Interfaces",
    "Build Configuration",
  ]);
  assert.equal(projectInfo(files).entry, "services/tickets.rs");
  assert.equal(
    groups.get("Services").filter((r) => r.name === "@tickets").length,
    2,
  );
  assert.ok(
    groups
      .get("Services")
      .some((r) => r.name === "@tickets+1" && r.role === "Query service"),
  );
  assert.ok(groups.get("Client").some((r) => r.name === "Client plugin"));
  assert.ok(
    groups
      .get("Dependencies")
      .some(
        (r) => r.name === "nft" && r.sources.includes("services/tickets.cpp"),
      ),
  );
  assert.equal(selectImplementation(files, "cpp"), "services/tickets.cpp");
  assert.equal(projectInfo(files).entry, "services/tickets.cpp");
  assert.deepEqual(
    groupsFor(files)
      .get("Services")
      .filter((r) => r.target)
      .map((r) => r.path),
    ["services/tickets.cpp"],
  );
  assert.equal(selectImplementation(files, "rust"), "services/tickets.rs");
  assert.deepEqual(files, original);
});

test("Partial manifest edits and old example folders stay browsable", async () => {
  const files = await ticketFiles();
  files.delete("services/tickets.cpp");
  assert.equal(projectInfo(files).switchable, false);
  assert.throws(() => selectImplementation(files, "cpp"));
  files.set("pside.json", enc("{"));
  assert.equal(projectInfo(files).switchable, false);
  assert.equal(groupsFor(files).get("Generated").length, 0);
  const old = await readTree(resolve(home, "examples/headcount"));
  assert.ok(
    groupsFor(old)
      .get("User Interface")
      .some((r) => r.path === "src/main.tsx"),
  );
});

for (const language of ["rust", "cpp"])
  test(
    language + " module, listing and UI have one editable path each",
    async () => {
      const files = await createProject("my-app", language);
      const groups = groupsFor(files);
      const path = "services/my_app." + (language === "rust" ? "rs" : "cpp");
      assert.equal(projectInfo(files).entry, path);
      assert.equal(projectInfo(files).switchable, false);
      assert.ok(
        groups
          .get("Services")
          .some((r) => r.path === path && r.name === "@my-app"),
      );
      assert.ok(
        groups.get("User Interface").some((r) => r.path === "ui/MyApp.tsx"),
      );
      assert.ok(groups.get("Tests").some((r) => r.path === "tests/ui.json"));
      assert.ok(
        groups.get("App Store").some((r) => r.path === "appstore/listing.md"),
      );
    },
  );

test("Generated shows live outputs only and can inspect schema metadata without executing Wasm", async () => {
  const files = await ticketFiles();
  const module = embedSchemas(
    Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0),
    new Map([["service.schema.json", enc("{}")]]),
  );
  const output = new Map([
    ["source/pside.json", files.get("pside.json")],
    ["psibase.json", files.get("psibase.json")],
    ["appstore/img/icon.svg", files.get("appstore/icon.svg")],
    ["site/_csp", files.get("ui/_csp")],
    ["site/app.js", enc("export default 1")],
    ["server/tickets.wasm", module],
    ["schema/tickets.json", enc("{}")],
  ]);
  const generated = groupsFor(files, output).get("Generated");
  assert.ok(generated.every((r) => r.generated));
  assert.deepEqual(generated.map((r) => r.path).sort(), [
    "schema/tickets.json",
    "server/tickets.wasm",
    "site/app.js",
  ]);
  const details = await binaryDetails("server/tickets.wasm", module);
  assert.match(details, /SHA-256\n[0-9a-f]{64}/);
  assert.match(details, /service.schema.json · 2 bytes/);
});
