// Maintainer check for projects that ship a complete psibase.explorer reference.
// Run on the output of a clean build, before publishing. No network access.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readTree } from "../host.mjs";
import { pairDocumentation } from "../developer.mjs";
import { releaseMethods, releaseTypes } from "../developer-reader.mjs";

const decoder = new TextDecoder("utf-8", {fatal:true});
const digest = data => createHash("sha256").update(data).digest("hex");

async function check(directory) {
  const files = await readTree(directory);
  function json(name) {
    assert(files.has(name), "Missing " + name);
    return JSON.parse(decoder.decode(files.get(name)));
  }
  const {account} = json("psibase.json");
  const docs = json("source/docs/api-reference.json");
  assert.equal(docs.format, "psibase.explorer");
  assert.equal(docs.version, 1);
  assert(files.get("source/docs/api-reference.md")?.length, "Missing Markdown reference");

  const schemas = [...files.keys()].filter(path => path.startsWith("schema/")).sort();
  assert.deepEqual(Object.keys(docs.files).sort(), schemas, "Schema inventory changed");
  for (const path of schemas)
    assert.equal(docs.files[path], digest(files.get(path)), "Review the changed schema " + path);
  const source = new Map([...files].filter(([p]) => p.startsWith("source/")).map(([p,b]) => [p.slice(7),b]));
  const release = await pairDocumentation({account, files, source, schemas});
  const expected = new Set();
  for (const [path, record] of Object.entries(docs.schemas)) {
    assert(schemas.includes(path), "Unknown schema " + path);
    assert.equal(record.sha256, docs.files[path], "Stale reference for " + path);
    assert(release.documentation.get(path)?.entries, "Unreadable reference for " + path);
    for (const key of Object.keys(record.entries)) expected.add(path + "/" + key);
  }
  const entries = [...releaseMethods(release), ...releaseTypes(release)];
  assert(entries.length, "No API entries found");
  let parameters = 0;
  for (const item of entries) {
    const key = [item.section,item.scope,item.name].join("/");
    const id = item.origin + "/" + key;
    assert(expected.delete(id), "Missing reference for " + id);
    const entry = docs.schemas[item.origin].entries[key];
    assert(item.description.trim() && entry.description?.trim(), "Missing description for " + id);
    assert(!/@\d+\b/.test(item.signature), "Unresolved internal type in " + id);
    if (item.result) assert(item.returns.trim(), "Missing return description for " + id);
    const params = item.parameters ?? [];
    assert.deepEqual(Object.keys(entry.params ?? {}).sort(), params.map(p=>p.name).sort(), "Check parameters for " + id);
    for (const param of params)
      assert(param.description.trim(), "Missing description for " + id + "/" + param.name);
    parameters += params.length;
  }
  assert.deepEqual([...expected], [], "Documentation mentions removed entries");
  console.log(account, schemas.length, "schema files,", entries.length, "API entries,", parameters, "parameters");
}

const releases = process.argv.slice(2);
if (!releases.length) throw Error("Usage: node test/check-release-reference.mjs RELEASE_FOLDER ...");
for (const directory of releases) await check(directory);
