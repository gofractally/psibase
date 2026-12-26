import assert from "node:assert/strict";
import test from "node:test";
import { checkoutFiles, pickCheckout } from "../ai-checkout.mjs";
import { byteCount } from "../files.mjs";

function entry(path, data = "sample", name = path.split("/").at(-1)) {
  const file = new File([data], name);
  Object.defineProperty(file, "webkitRelativePath", { value: path });
  return file;
}

test("selection is read only, relative to a single folder and safe for SDK paths", async () => {
  const paths = [
    "rust/service.rs",
    "include/api.h",
    "services/Tickets.cpp",
    "include/Nft.hpp",
    "client/test.tsx",
    "ui/app.css",
    "docs/README.md",
    "pside.json",
    "Cargo.toml",
    "CMakeLists.txt",
    "ui/queries/items.graphql",
  ];
  const picks = paths.map((path) => entry("project/" + path, path));
  for (const path of [
    ".git/config.ts",
    "a/.git/refs/test.rs",
    ".hidden.json",
    "a/../../x.ts",
    "a/bad\\name.rs",
    "src/../bad.ts",
    "bad /name.md",
    "/absolute.md",
    "x/\u202ename.md",
    "npm/node_modules/sub/one.ts",
    "vendor/a.cc",
    "deps/b.h",
    "external/lib.rs",
    "third-party/x.cpp",
    "target/a.rs",
    "build-native/headers/h.h",
    "coverage/index.html",
    "dist/app.js",
    "a/bundle.min.js",
    "credentials.json",
    "secrets.txt",
    "env.local.json",
    "folder/backup.key.json",
    "settings/api-key.txt",
    "configs/keypair.json",
    "local/keys/app.json",
    "access_token.txt",
    "passphrase.txt",
    "s.bin",
    "vault.pfx",
    "client.wasm",
    "font.woff2",
    "client.wasm.br",
    "worker.js.map",
  ]) {
    const ignored = entry("project/" + path);
    ignored.slice = () => {
      throw Error("must never read " + path);
    };
    picks.push(ignored);
  }
  picks.push(
    entry("other/index.ts"),
    entry("project-2/a.ts"),
    entry("project/wrong.ts", "sample", "x.ts"),
  );
  const result = await checkoutFiles(picks);
  assert.equal(result.name, "project");
  assert.equal(result.count, paths.length);
  assert.equal(result.truncated, false);
  assert.deepEqual([...result.files.keys()].sort(), paths.sort());
  for (const [path, bytes] of result.files) {
    assert.ok(bytes instanceof Uint8Array);
    assert.equal(new TextDecoder().decode(bytes), path);
  }
});

test("binary, malformed and credential-bearing files are excluded", async () => {
  const data = [
    "API_KEY='this-was-a-fixture'",
    '{"password":"sample_password_here"}',
    "-----BEGIN OPENSSH PRIVATE KEY-----",
    "github_pat_" + "C".repeat(50),
    "Authorization: Bearer " + "A".repeat(30),
    "http://test:userpw@local.invalid",
    "item\0data",
    new Uint8Array([0xff, 0xee, 0x11]),
  ];
  const result = await checkoutFiles([
    entry("project/index.ts", "hello"),
    ...data.map((value, i) => entry("project/source-" + i + ".md", value)),
  ]);
  assert.deepEqual([...result.files.keys()], ["index.ts"]);
  await assert.rejects(checkoutFiles([entry(".git/list.ts")]), /source folder/);
  await assert.rejects(checkoutFiles([entry("project/.env")]), /No eligible/);
  await assert.rejects(checkoutFiles([entry("flat.txt")]), /No eligible/);
  await assert.rejects(checkoutFiles([]), /source folder/);
});

test("the byte budget prioritizes source over large fixtures and never reads oversized files", async () => {
  const mib = 1024 * 1024;
  const blob = new Blob(["a".repeat(mib)]);
  const entries = Array.from({ length: 81 }, (_, i) => ({
    name: i + ".json",
    webkitRelativePath: "app/" + i + ".json",
    size: mib,
    slice: (start, end) => blob.slice(start, end),
  }));
  let oversizedRead = false;
  entries.push({
    name: "large.rs",
    webkitRelativePath: "app/large.rs",
    size: mib + 1,
    slice() {
      oversizedRead = true;
    },
  });
  entries.push(entry("app/service.rs", "fn main() {}"));
  const result = await checkoutFiles(entries);
  assert.ok(result.files.has("service.rs"));
  assert.equal(result.count, 80);
  assert.ok(byteCount(result.files) <= 80 * mib);
  assert.equal(result.truncated, true);
  assert.equal(oversizedRead, false);
});

test("picker requires user selection, retains no input and handles cancellation", async (t) => {
  let clicked = 0,
    removed = 0;
  const inputs = [];
  const old = Object.getOwnPropertyDescriptor(globalThis, "document");
  t.after(() =>
    old
      ? Object.defineProperty(globalThis, "document", old)
      : delete globalThis.document,
  );
  globalThis.document = {
    createElement(name) {
      assert.equal(name, "input");
      return {
        webkitdirectory: false,
        remove() {
          removed++;
        },
        click() {
          assert.equal(this.webkitdirectory, true);
          assert.equal(this.multiple, true);
          assert.equal(this.type, "file");
          clicked++;
        },
      };
    },
    body: { append: (input) => inputs.push(input) },
  };
  const request = pickCheckout();
  assert.equal(clicked, 1);
  const input = inputs[0];
  input.files = [entry("project/ui.tsx")];
  input.onchange();
  const result = await request;
  assert.equal(result.count, 1);
  assert.equal(removed, 1);
  const cancelled = pickCheckout();
  inputs.at(-1).oncancel();
  await assert.rejects(cancelled, { name: "AbortError" });
  const c = new AbortController();
  const pending = pickCheckout(c.signal);
  c.abort();
  await assert.rejects(pending, { name: "AbortError" });
  await assert.rejects(pickCheckout(c.signal), { name: "AbortError" });
  assert.equal(clicked, 3);
  assert.equal(removed, 3);
});
