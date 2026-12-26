// A detached statement about one reproducible web build. The eventual
// listing must obtain and rebuild the source independently of the claimant.
import { localInput } from "./project.mjs";
import { fingerprint, safePath } from "./files.mjs";
const readJson = (b) =>
  JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(b));
export function profile(files) {
  const m = readJson(files.get("pside.json"));
  if (m.selfHost !== undefined) return "self";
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
  const actual = await fingerprint(
    new Map(
      await Promise.all(
        inputs.map(async (path) => [safePath(path), await read(path)]),
      ),
    ),
  );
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
