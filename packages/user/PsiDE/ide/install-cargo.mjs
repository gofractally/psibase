// SDK maintainer only. Install a checked Cargo dependency pack, never a
// publisher's output directory, into a new trusted PsiDE release.
import { root, sha, cargoTools, resolveUnits } from "./cargo-driver.mjs";
import { home, readTree } from "./host.mjs";
import {
  readFile,
  mkdir,
  writeFile,
  rename,
  rm,
  mkdtemp,
} from "node:fs/promises";
import { join, resolve } from "node:path";
import { safePath } from "./files.mjs";
const folder = resolve(process.argv[2] || "");
const output = join(home, "sdk/cargo");
if (!process.argv[2] || folder === resolve(output))
  throw Error("Pass an independent SDK staging folder.");
const data = await readFile(join(folder, "manifest.json"));
const manifest = JSON.parse(data);
if (
  manifest.incomplete ||
  manifest.compilerSha256 !==
    (await sha(await readFile(join(home, "sdk/rust/rustc.wasm"))))
)
  throw Error("Expected a complete pack and its matching compiler.");
const src = await readTree(join(home, "examples/tickets"));
const plan = await resolveUnits(src, manifest, await cargoTools());
if (plan.size !== 7) throw Error("Missing Tickets compilation units.");
const temp = await mkdtemp(join(output, "staging-"));
try {
  const seen = new Set();
  for (const { path, sha256, size } of manifest.files) {
    safePath(path.slice(1));
    if (
      !/^\/(sysroot|deps|work)\//.test(path) ||
      path.startsWith(root + "/") ||
      seen.has(path) ||
      !/^[0-9a-f]{64}$/.test(sha256) ||
      /^\/deps\/(lib)?(r_)?(tickets|verify_tkt)/.test(path)
    )
      throw Error("Unexpected SDK input " + path);
    seen.add(path);
    const bytes = await readFile(join(folder, "files", sha256));
    if (bytes.length !== size || (await sha(bytes)) !== sha256)
      throw Error("Input hash mismatch for " + path);
    await writeFile(join(temp, sha256), bytes);
  }
  const old = await mkdtemp(join(output, "previous-"));
  const dest = join(output, "files");
  await mkdir(dest, { recursive: true });
  await rename(dest, join(old, "files"));
  try {
    await rename(temp, dest);
    await writeFile(join(output, "manifest.json"), data);
  } catch (err) {
    await rm(dest, { recursive: true, force: true });
    await rename(join(old, "files"), dest);
    throw err;
  }
  await rm(old, { recursive: true, force: true });
  console.log(
    plan.size,
    "app crates and",
    manifest.files.length,
    "SDK inputs ready. Run node lock-sdk.mjs.",
  );
} finally {
  await rm(temp, { recursive: true, force: true });
}
