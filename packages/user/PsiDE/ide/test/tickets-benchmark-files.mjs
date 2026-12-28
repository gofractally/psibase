import assert from "node:assert/strict";
import { readdir, readFile } from "node:fs/promises";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

// The editor's release container has fixed metadata. Repack psidk's directory
// independently and compare the whole ZIP in addition to each uncompressed file.
export async function pack(sdk, files) {
  await import(pathToFileURL(join(sdk, "sdk/jszip.js")).href);
  const zip = new globalThis.JSZip();
  for (const path of [...files.keys()].sort())
    zip.file(path, files.get(path), {
      date: new Date("2000-01-01T00:00:00Z"),
      createFolders: false,
      unixPermissions: 0o100644,
    });
  return zip.generateAsync({
    type: "nodebuffer",
    compression: "STORE",
    platform: "UNIX",
  });
}

// Avoid the project importer's ignore list when inspecting generated files.
export async function fullTree(root, prefix = "", result = new Map()) {
  for (const entry of await readdir(join(root, prefix), {
    withFileTypes: true,
  })) {
    const name = prefix + entry.name;
    if (entry.isDirectory()) await fullTree(root, name + "/", result);
    else {
      assert(entry.isFile(), name);
      result.set(name, await readFile(join(root, name)));
    }
  }
  return result;
}

export function compareFiles(actual, expected) {
  const paths = [...new Set([...actual.keys(), ...expected.keys()])].sort();
  const changed = paths.filter(
    (path) => !actual.has(path) || !expected.has(path) ||
      !Buffer.from(actual.get(path)).equals(expected.get(path)),
  );
  assert.deepEqual(changed, [], "Mismatched files: " + changed.join(", "));
}

// The CLI prints its selected limit separately from the peak count of
// concurrently running compiler jobs. Old SDKs and browser logs only
// expose per-batch caps, from which concurrency cannot be inferred.
export function parseJobs(log) {
  const match = log.match(
    /^Compiler jobs\s+limit (\d+) · peak (\d+) · fallbacks (\d+)$/m,
  );
  if (match) return {
    limit: Number(match[1]),
    peak: Number(match[2]),
    fallbacks: Number(match[3]),
  };
}
