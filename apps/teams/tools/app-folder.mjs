// Puts the folder to deploy together: node tools/app-folder.mjs <plugin.wasm> <folder>
//
//   psibase.json            what the folder is: an app of pages, no code
//   profile.json            the app's name, one line, its category
//   terms-of-service.md
//   appstore/               the store's description, icon, screenshots
//   client/
//     client-plugin.wasm.br the client plugin, asked for as /client/client-plugin.wasm
//   site/                   the pages (already put there by build.sh)
//     _csp                  the site's content policy, on one line
//
// There is no server/: nothing of this app runs on the chain.
import { copyFileSync, cpSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { brotliCompressSync, constants } from "node:zlib";

const [pluginFile, folder] = process.argv.slice(2);
const app = JSON.parse(readFileSync("psibase.json", "utf8"));
// The host loads a plugin only under a name of at most ten characters.
if (!/^[a-z][a-z0-9]*(-[a-z0-9]+)*$/.test(app.account) || app.account.length > 10) {
    console.error(`app-folder: "account" in psibase.json must be an app's name: a letter first, then a-z, 0-9 and single hyphens, ten characters at most; not ${JSON.stringify(app.account)}`);
    process.exit(1);
}
const put = (to, bytes) => {
    mkdirSync(join(folder, to, ".."), { recursive: true });
    writeFileSync(join(folder, `${to}.part`), bytes);
    renameSync(join(folder, `${to}.part`), join(folder, to));
};
put("client/client-plugin.wasm.br", brotliCompressSync(readFileSync(pluginFile), { params: { [constants.BROTLI_PARAM_QUALITY]: 11, [constants.BROTLI_PARAM_LGWIN]: 22 } }));
put("site/_csp", app.site["content-policy"]);
for (const file of ["psibase.json", "profile.json", "terms-of-service.md"]) put(file, readFileSync(file));
cpSync("appstore", join(folder, "appstore"), { recursive: true });
