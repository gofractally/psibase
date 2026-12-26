// The offline manifest describes the decoded response bytes. Only compress
// after prepareOffline, and only in a fresh Files staging directory.
import { readFile, readdir, unlink, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { brotliCompress, constants } from "node:zlib";
import { promisify } from "node:util";
import { createHash } from "node:crypto";

const compress = promisify(brotliCompress);

export async function packHostedSDK(site, manifest) {
  // Different encoders may round-trip perfectly and still change a Files CID.
  if (process.versions.brotli !== "1.2.0")
    throw Error("Hosted releases require Brotli 1.2.0 (Node 22.22.2).");
  const files = [];
  async function walk(path) {
    for (const d of await readdir(join(site, path), { withFileTypes: true })) {
      const name = path + "/" + d.name;
      if (d.isDirectory()) await walk(name);
      else if (d.isFile() && !name.endsWith(".br") && Object.hasOwn(manifest, name))
        files.push(name);
      else throw Error("Unexpected SDK entry " + name);
    }
  }
  await walk("sdk");
  if (files.length !== Object.keys(manifest).filter(k => k.startsWith("sdk/")).length)
    throw Error("Incomplete hosted SDK.");
  async function worker() {
    while (files.length) {
      const key = files.pop();
      const path = join(site, key);
      const raw = await readFile(path);
      const input = manifest[key];
      if (raw.length !== input.bytes || createHash("sha256").update(raw).digest("hex") !== input.sha256)
        throw Error("SDK input mismatch " + key);
      if (raw.length <= 131072) continue;
      const encoded = await compress(raw, {
        params: { [constants.BROTLI_PARAM_QUALITY]: 3 },
      });
      if (encoded.length >= raw.length) continue;
      await writeFile(path + ".br", encoded, { flag: "wx" });
      await unlink(path);
    }
  }
  await Promise.all(Array.from({ length: 4 }, worker));
}
