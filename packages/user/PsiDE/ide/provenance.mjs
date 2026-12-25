// A detached statement about one reproducible web build. The eventual
// listing must obtain and rebuild the source independently of the claimant.
import { localInput } from "./project.mjs";
import { digest, fingerprint, fingerprintInputs } from "./files.mjs";
// The published Cargo lock covers both implementations. Keep its exact file
// list and digest even on a Rust-only device. Only the unused Clang binary
// can be represented by its SDK digest. Never take this value from a project.
export const clangDigest =
  "493a5ec54ee2c35618968d88209c3f716e231cf75baa6142cba66ab2357da81a";
const readJson = (b) =>
  JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(b));
export function profile(files) {
  const m = readJson(files.get("pside.json"));
  if (m.cargo !== undefined) return "cargo";
  if (m.rust && m.cpp) throw Error("Use one module language per project.");
  return m.rust ? "rust" : m.cpp ? "cpp" : "web";
}
export async function checkSDK(files, read = localInput) {
  const kind = profile(files);
  if (!files.has("pside.lock"))
    throw Error(
      "Add the SDK lock and commit your source before creating a build record.",
    );
  const lock = readJson(files.get("pside.lock"));
  if (
    lock.format !== 1 ||
    lock.algorithm !== "sha256-file-list-v1" ||
    lock.profile !== "pside-" + kind ||
    !/^[a-f0-9]{64}$/.test(lock.sdk)
  )
    throw Error("Unsupported pside.lock.");
  const inputs = readJson(await read("sdk/" + kind + "-inputs.json"));
  const rustOnly = kind === "cargo" &&
    readJson(files.get("pside.json")).implementation === "rust";
  const actual = await fingerprintInputs(inputs, async (path) => {
    if (rustOnly && path === "sdk/cpp/clang.wasm") return clangDigest;
    return digest(await read(path));
  });
  if (actual !== lock.sdk)
    throw Error(
      "The SDK differs from pside.lock. Restore the pinned inputs before release.",
    );
  return actual;
}
export async function record(files, result, commit, tree, sdk) {
  if (!/^[a-f0-9]{40}$/.test(commit) || !/^[a-f0-9]{40}$/.test(tree))
    throw Error("A full Git commit and tree ID are required.");
  return {
    format: 1,
    account: result.account,
    source: { git: "sha1", commit, tree, files: await fingerprint(files) },
    profile: profile(files),
    sdk,
    release: await fingerprint(result.files),
  };
}
export const recordText = (value) => JSON.stringify(value, null, 2) + "\n";
