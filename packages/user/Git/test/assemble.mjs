// Always check rejected inputs. Set GIT_CLIENT_WASM to test a real release too.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const assembler = fileURLToPath(new URL("../assemble.mjs", import.meta.url));

test("Git assembles a directly deployable Files tree", async (t) => {
  const dir = await mkdtemp(join(tmpdir(), "git-assemble-"));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const plugin = join(dir, "git_client_plugin.wasm");
  const output = join(dir, "release");
  const run = () =>
    spawnSync(process.execPath, [assembler, plugin, dir, output], {
      encoding: "utf8",
    });
  // Valid, distinguishable minimal modules, each with a custom section.
  const module = (tag) => Buffer.from("0061736d01000000000201" + tag, "hex");
  const schema = (service, actions) => ({
    service,
    actions: Object.fromEntries(actions.map((a) => [a, { params: {} }])),
  });
  const service = schema("git", [
    "registerKey",
    "revokeKey",
    "getKey",
    "getKeys",
  ]);
  const query = schema("git+1", ["serveSys"]);
  const original = (doc) => JSON.stringify(doc, null, 2) + "\n";
  const setSchemas = async (s, q) => {
    await writeFile(join(dir, "git.schema.json"), original(s));
    await writeFile(join(dir, "r-git.schema.json"), original(q));
  };
  await writeFile(plugin, module("61"));
  const view = process.env.GIT_VIEW_WASM ? await readFile(process.env.GIT_VIEW_WASM) : module("64");
  await writeFile(join(dir, "git_cli_view.wasm"), view);
  await writeFile(join(dir, "git.wasm"), module("62"));
  await writeFile(join(dir, "r-git.wasm"), module("63"));
  const graphql = "type Query { version: String! }\n";
  await writeFile(join(dir, "r-git.query.graphql"), graphql);

  for (const [s, q, message] of [
    [query, service, /service schema for git\b/],
    [service, service, /service schema for git\+1/],
    [schema("git", ["registerKey"]), query, /action revokeKey/],
    [service, schema("git+1", []), /action serveSys/],
  ]) {
    await setSchemas(s, q);
    const { status, stderr } = run();
    assert.notEqual(status, 0);
    assert.match(stderr, message);
  }

  await setSchemas(service, query);
  const missing = run();
  assert.notEqual(missing.status, 0);
  assert.match(missing.stderr, /Missing live query schema export/);
  if (!process.env.GIT_CLIENT_WASM) {
    t.diagnostic("Set GIT_CLIENT_WASM to also test assembly with the compiled plugin.");
    return;
  }
  await rm(output, { recursive: true, force: true });
  const compiled = await readFile(process.env.GIT_CLIENT_WASM);
  await writeFile(plugin, compiled);
  const { status, stderr } = run();
  assert.equal(status, 0, stderr);
  const read = (name) => readFile(join(output, name), "utf8");
  const manifest = await read("psibase.json");
  assert.equal(manifest, JSON.stringify(JSON.parse(manifest)) + "\n");
  assert.deepEqual(JSON.parse(manifest).code, {
    "server/service.wasm": "",
    "server/query.wasm": "+1",
  });
  assert.deepEqual((await readdir(join(output, "server"))).sort(), [
    "query.schema.json",
    "query.wasm",
    "service.schema.json",
    "service.wasm",
  ]);
  for (const [role, doc, tag] of [
    ["service", service, "62"],
    ["query", query, "63"],
  ]) {
    assert.deepEqual(
      await readFile(join(output, "server", role + ".wasm")),
      module(tag),
    );
    assert.equal(
      await read("server/" + role + ".schema.json"),
      JSON.stringify(doc) + "\n",
    );
    assert.equal(await read("schema/" + doc.service + ".json"), original(doc));
  }
  assert.equal(await read("schema/schema.graphql"), graphql);
  assert.deepEqual(
    await readFile(join(output, "client/client-plugin.wasm")),
    compiled,
  );
  assert.deepEqual(await readFile(join(output, "cli/cli.wasm")), view);
  assert.match(await read("schema/live.graphql"), /type Query/);
  assert.match(await read("site/live-query.mjs"), /pqlQuery/);
  assert.match(await read("site/__offline__/sw.js"), /live-query.mjs/);
  assert.match(run().stderr, /empty output directory/);
});
