// Optional applications verified at package time and shipped in the signed
// bundle. Only the native boot path chooses these files. They are never
// read from a project, a download or an editor request.
import { join } from "node:path";
import { mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { deploy, isPrimary } from "./deploy.mjs";
import { createTree } from "../lib/PsiDE/host.mjs";
import { unpack } from "../lib/PsiDE/archive.mjs";

export async function installStarters({ chain, prefix, enroll, signal, update, onLog }) {
  const folder = join(prefix, "starters");
  const list = await readdir(folder).catch(e => {
    if (e.code !== "ENOENT") throw e;
    return [];
  });
  for (const file of list.filter(name => name.endsWith(".zip")).sort()) {
    signal.throwIfAborted();
    const app = file.slice(0, -4);
    if (!isPrimary(app)) throw Error("Invalid starter name");
    const receipt = JSON.parse(await readFile(join(folder, app + ".json"), "utf8"));
    const existing = await readdir(chain.data);
    const done = join(chain.data, "starter-" + app + ".json");
    if (existing.includes("starter-" + app + ".json")) continue;
    // A later user build, or another existing installation, always wins.
    if (existing.includes("deployment-" + app + ".json")) {
      const previous = JSON.parse(await readFile(join(chain.data, "deployment-" + app + ".json"), "utf8"));
      if (previous.bundle !== receipt.bundle) continue;
    }
    const temp = await mkdtemp(join(chain.data, "starter-install-"));
    try {
      const zip = join(folder, file);
      const release = join(temp, "release");
      update(app);
      const files = await unpack(new Uint8Array(await readFile(zip)));
      await createTree(release, files);
      const result = await deploy({ list: true, chain, prefix, release, zip, report: receipt, onLog });
      if (result.account !== app) throw Error("Starter account mismatch");
      await enroll(app);
      await writeFile(done, JSON.stringify({ bundle:result.bundle, chainId:chain.chainId })+"\n",
                      {flag:"wx",mode:0o600});
    } finally {
      await rm(temp, { force: true, recursive: true });
    }
  }
}
