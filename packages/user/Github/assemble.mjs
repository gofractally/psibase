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
const [, , plugin, out] = process.argv;
if (!plugin || !out)
  throw Error(
    "Usage: node assemble.mjs github_client_plugin.wasm release-directory",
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
for (const path of [
  "files",
  "git",
  "git-exchange",
  "github",
  "github-full",
  "github-vault",
])
  await copyFile(
    join(base, "../PsiDE/ide", path + ".mjs"),
    join(target, "site", path + ".mjs"),
  );
await mkdir(join(target, "client"));
await copyFile(plugin, join(target, "client/client-plugin.wasm"));

const {assembleLive}=await import("../PsiDE/ide/assemble-live.mjs");
await assembleLive(target,base,"github");
