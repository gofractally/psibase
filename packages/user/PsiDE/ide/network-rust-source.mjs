// Offline exporter only. Publish the exact files consumed by network-rust,
// excluding generated schemas, built artifacts and Cargo's machine state.
import { readFile, readdir, lstat } from "node:fs/promises";
import { join } from "node:path";
import { safePath } from "./files.mjs";

export async function exportNetworkRustSources(account, packagesDirectory) {
  const profile = JSON.parse(
    await readFile(
      new URL("./sdk/cargo/network-rust.json", import.meta.url),
      "utf8",
    ),
  );
  if (!Object.hasOwn(profile.apps, account))
    throw Error("Unknown network profile.");
  const app = profile.apps[account];
  const root = join(packagesDirectory, app.path);
  const files = new Map();
  const include = async (path) => {
    const filename = join(root, safePath(path));
    if (!(await lstat(filename)).isFile())
      throw Error("Expected a source file: " + path);
    files.set(path, new Uint8Array(await readFile(filename)));
  };
  for (const { root: dir } of app.units) {
    await include(dir + "/Cargo.toml");
    const src = dir + "/src";
    for (const file of (
      await readdir(join(root, src), { recursive: true })
    ).sort()) {
      if (file.endsWith(".rs")) await include(src + "/" + file);
    }
  }
  for (const path of app.additional) await include(path);
  return new Map([...files].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)));
}
