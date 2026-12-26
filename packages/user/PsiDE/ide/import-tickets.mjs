// SDK maintenance only. Import the committed Rust package and verify that its
// schemas and distributed plugin binaries match the pinned test network.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliDecompressSync } from "node:zlib";
import { safePath } from "./files.mjs";
import "./sdk/jszip.js";

const root = fileURLToPath(
  new URL("./test/native-ticket-reference/", import.meta.url),
);
const update = process.argv.includes("--update");
const args = process.argv.slice(2).filter((arg) => arg !== "--update");
if (args.length > 2 || args.some((a) => a.startsWith("-")))
  throw Error("node import-tickets.mjs [checkout] [Tickets.psi] [--update]");
const checkout = resolve(args[0] || "../psibase");
const sdk = join(checkout, "packages/user/PsiDE/test-chain/kit");
const pkg = "packages/user/Tickets";
const git = (...args) => execFileSync("git", ["-C", checkout, ...args]);
const hash = (data) => createHash("sha256").update(data).digest("hex");
// The native test fixture identifies a particular release. Checking a
// newer checkout must still verify the recorded Git tree for that release.
const commit = update
  ? git("log", "-1", "--format=%H", "--", pkg).toString().trim()
  : JSON.parse(await readFile(join(root, "tickets.lock"), "utf8")).commit;
if (!/^[0-9a-f]{40}$/.test(commit))
  throw Error("Invalid native fixture commit.");
const tree = git("rev-parse", commit + ":" + pkg)
  .toString()
  .trim();
const services = JSON.parse(
  await readFile(join(sdk, "services.json")),
).services.filter((x) => x.package === "Tickets");
const archive = await readFile(
  resolve(
    args[1] || join(checkout, "build/share/psibase/packages/Tickets.psi"),
  ),
);
if (
  services.length !== 3 ||
  !["tickets", "tickets+1", "verify-tkt"].every((name) =>
    services.some((s) => s.account === name),
  ) ||
  services.some((s) => s.archive !== hash(archive))
)
  throw Error(
    "Tickets.psi differs from the chain kit. Recheck the network release.",
  );
const zip = await globalThis.JSZip.loadAsync(archive);
const extract = (name) => zip.file(name).async("nodebuffer");
const sources = {};
const inputs = new Map();
for (const path of git("ls-tree", "-r", "--name-only", "-z", tree)
  .toString()
  .split("\0")
  .filter(Boolean)) {
  if (
    !/^(?:Cargo\.toml|src\/lib\.rs|tickets_package\.rs|(?:services|shared|cli|client|tests)\/.+\.(?:rs|cpp|hpp)|(?:service|query-service|verify|core|client-plugin|cli-view)\/.+\.(?:rs|bin|toml|graphql))$/.test(
      path,
    )
  )
    continue;
  const data = git("show", commit + ":" + pkg + "/" + safePath(path));
  sources[path] = hash(data);
  inputs.set(path, data);
}
const entries = inputs.has("tickets_package.rs")
  ? [
      "services/tickets.rs",
      "client/tickets_plugin.rs",
      "services/verify_tkt.rs",
      "services/tickets_query.rs",
    ]
  : [
      "service/src/lib.rs",
      "client-plugin/src/lib.rs",
      "verify/src/lib.rs",
      "query-service/src/lib.rs",
    ];
for (const path of entries) {
  if (!inputs.has(path)) throw Error("Missing committed source " + path);
}
for (const entry of services) {
  const stem = "service/" + entry.account.replace("+", "/");
  const bytes = await extract(stem + ".wasm");
  if (hash(bytes) !== entry.sha256)
    throw Error(entry.account + " Wasm mismatch");
  const schema = await extract(stem + ".json");
  if (entry.schema && hash(schema) !== entry.schema)
    throw Error(entry.account + " action schema mismatch");
  inputs.set("schema/" + entry.account.replace("+1", "-rpc") + ".json", schema);
}
inputs.set(
  "schema/node.graphql",
  await extract("service/tickets/1.query.graphql"),
);
inputs.set(
  "schema/tickets.ui-events.json",
  await extract("service/tickets.ui-events.json"),
);
const binaries = {};
for (const path of ["client/client-plugin.wasm", "cli/cli.wasm"]) {
  const data = brotliDecompressSync(
    await extract("site/tickets/" + path + ".br"),
  );
  if (!data.equals(await readFile(join(root, "release", path))))
    throw Error(
      "Update the prebuilt release/" + path + " to the pinned package first.",
    );
  binaries["release/" + path] = hash(data);
}
for (const name of ["schema.bin", "schema.graphql"]) {
  if (
    !inputs
      .get("client-plugin/api/" + name)
      .equals(await readFile(join(root, "schema", name)))
  )
    throw Error("Client schema mismatch for " + name);
}
const reference = {
  format: 1,
  package: pkg,
  commit,
  tree,
  sources,
  binaries,
  services,
};
inputs.set("tickets.lock", JSON.stringify(reference, null, 2) + "\n");
for (const [path, data] of inputs) {
  const dest = join(root, safePath(path));
  if (update) {
    await mkdir(dirname(dest), { recursive: true });
    await writeFile(dest, data);
  } else if (!(await readFile(dest)).equals(Buffer.from(data))) {
    throw Error(
      "The local example differs at " +
        path +
        ". Review the change before using --update.",
    );
  }
}
console.log(
  update ? "Imported" : "Verified",
  Object.keys(sources).length,
  "Rust package files at",
  commit,
);
console.log("Verified", services.length, "services and both prebuilt modules");
