import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { exportNetworkSite } from "../network-site-source.mjs";

test("Tokens exports its handwritten validator outside generated schema folders", async () => {
  const packages = new URL("../../../../", import.meta.url);
  const files = await exportNetworkSite("tokens", fileURLToPath(packages));
  const source = await readFile(new URL("shared-ui/lib/schemas/account.ts", packages));
  assert.deepEqual(files.get("ui/shared/lib/validation/account.ts"), new Uint8Array(source));
  for (const [path, data] of files) {
    if (!/\.tsx?$/.test(path)) continue;
    assert.doesNotMatch(path, /\/schemas?\//);
    assert.doesNotMatch(new TextDecoder().decode(data), /schemas\/account\b/, path);
  }
  for (const [file, specifier] of [
    ["src/lib/wallet.ts", "@shared/lib/validation/account"],
    ["shared/lib/query-keys.ts", "./validation/account"],
    ["shared/hooks/use-profile.ts", "../lib/validation/account"],
  ]) {
    const text = new TextDecoder().decode(files.get("ui/" + file));
    assert.ok(text.includes(specifier), file);
  }
});
