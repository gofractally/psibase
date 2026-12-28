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
// Read both client artifacts from the same build before writing any files.
const client = await readFile(plugin);
const cli = await readFile(join(dirname(plugin), "github_cli_view.wasm"));
if (!WebAssembly.validate(client) || !WebAssembly.validate(cli))
  throw Error("Expected a valid client plugin and terminal view.");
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
await writeFile(join(target, "client/client-plugin.wasm"), client);
await mkdir(join(target, "cli"));
await writeFile(join(target, "cli/cli.wasm"), cli);

const {assembleLive}=await import("../PsiDE/ide/assemble-live.mjs");
await assembleLive(target,base,"github");
