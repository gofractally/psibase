// Run against the assembled app, before signing. No node, keychain or network.
import assert from "node:assert/strict";
import test from "node:test";
import { readFile } from "node:fs/promises";
import { join,resolve } from "node:path";
import { pathToFileURL } from "node:url";

const resources = resolve(process.env.PSIDE_RESOURCES ?? "PsiDE.app/Contents/Resources");
const desk = join(resources, "lib/PsiDE");
const load = file => import(pathToFileURL(join(desk,file)));
const { profile, lockFile, checkPinned, toolchain } = await load("sdk/toolchains.mjs");
const { readTree } = await load("host.mjs");
const snapshot = spec => new Map([["pside.json",Buffer.from(JSON.stringify(spec))]]);

test("desktop and CLI select the checked profile for every ordinary template", async () => {
  for (const [name, kind] of [["react","web"],["cpp","cpp"],["rust","rust"],["funding","cargo"]]) {
    const files = await readTree(join(desk, "templates", name));
    assert.equal(profile(files),kind);
    assert.equal(lockFile(files),"sdk/current/sdk/"+kind+".lock");
    const { sdk } = JSON.parse(await readFile(join(desk,lockFile(files))));
    assert.equal(await checkPinned(files),sdk);
  }
});
test("self-hosting checks the shipped compiler and refuses substituted locks", async () => {
  const files = snapshot({ selfHost: {format:1, app:"github"} });
  const installed = await readFile(join(desk,lockFile(files)));
  files.set("pside.lock",installed);
  assert.equal(await checkPinned(files), JSON.parse(installed).sdk);
  assert.equal(typeof (await toolchain(files)).verifyBundle, "function");
  files.set("pside.lock", Buffer.from(JSON.stringify({...JSON.parse(installed),sdk:"0".repeat(64)})));
  await assert.rejects(checkPinned(files),/SDK|lock/);
});
test("network packages and their bundled sources use the desktop extension", async () => {
  const files = snapshot({format:"network-v1",network:{extensions:[]}});
  assert.equal(lockFile(files),"sdk/extended.lock");
  const release = new Map([["source/pside.json",files.get("pside.json")]]);
  const compiler = await toolchain(files);
  assert.equal(typeof compiler.verifyBundle,"function");
  assert.equal(await toolchain(release), compiler);
});
