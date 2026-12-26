import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { resolve, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import {
  mkdir,
  readdir,
  cp,
  copyFile,
  writeFile,
  readFile,
} from "node:fs/promises";
const base = dirname(fileURLToPath(import.meta.url));
const [, , plugin, out, macZip] = process.argv;
if (!plugin || !out)
  throw Error(
    "Usage: node assemble.mjs ai_client_plugin.wasm release-directory [notarized-mac.zip]",
  );
const target = resolve(out);
await mkdir(target, { recursive: true });
if ((await readdir(target)).length)
  throw Error("Use an empty release directory.");
const config = JSON.parse(await readFile(join(base, "psibase.json"), "utf8"));
for (const file of [
  "psibase.json",
  "profile.json",
  "terms-of-service.md",
  "appstore",
  "site",
])
  await cp(join(base, file), join(target, file), { recursive: true });
await writeFile(join(target, "site", "_csp"), config.site["content-policy"]);
await copyFile(
  join(base, "appstore/img/icon.svg"),
  join(target, "site/icon.svg"),
);
await mkdir(join(target, "client"));
await copyFile(plugin, join(target, "client/client-plugin.wasm"));

// Verify the copy that will ship. The app never downloads executable code
// from an external URL or advertises an ad-hoc development build.
if (macZip) {
  const archive = join(target, "site", "Psibase-AI-macOS.zip");
  await copyFile(macZip, archive);
  try {
    execFileSync(
      "/bin/bash",
      [join(base, "apple/verify-release.sh"), archive],
      { stdio: "inherit" },
    );
    const bytes = await readFile(archive);
    const record = {
      size: (bytes.length / 1000000).toFixed(1),
      sha256: createHash("sha256").update(bytes).digest("hex"),
    };
    await writeFile(
      join(target, "site", "apple-release.js"),
      "export const appleRelease = " + JSON.stringify(record) + ";\n",
    );
  } catch (e) {
    await (await import("node:fs/promises")).unlink(archive);
    throw e;
  }
}
