// Puts the Bitcoin wallet together as an APP FOLDER, to deploy with
// `psibase files upload` / `deploy` / `list` (packages/user/Ipfs/APP.md,
// packages/user/AppStore/STORE.md) instead of installing the package:
//
//   node app-folder.mjs <folder>        (after the page is built: ui/dist)
//
//   psibase.json    the manifest: a site, no code (the wallet is pages only)
//   profile.json    its profile in the app store
//   appstore/       its listing: listing.md, img/icon.svg, img/screenshot-<n>.png
//   site/           ui/dist, with the two settings the package's
//                   postinstall gives `sites`, as files: _spa and _csp
import { cpSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const folder = process.argv[2];
if (!folder) {
    console.error("usage: node app-folder.mjs <folder>");
    process.exit(1);
}
if (!existsSync(join(here, "ui", "dist", "index.html"))) {
    console.error("ui/dist is not built: build the page first (ninja BtcWallet_js, or yarn build in ui/)");
    process.exit(1);
}
const app = JSON.parse(readFileSync(join(here, "psibase.json"), "utf8"));
mkdirSync(folder, { recursive: true });
cpSync(join(here, "ui", "dist"), join(folder, "site"), { recursive: true });
writeFileSync(join(folder, "site", "_spa"), "");
writeFileSync(join(folder, "site", "_csp"), app.site["content-policy"]);
cpSync(join(here, "psibase.json"), join(folder, "psibase.json"));
cpSync(join(here, "profile.json"), join(folder, "profile.json"));
cpSync(join(here, "appstore"), join(folder, "appstore"), { recursive: true });
console.log(`Bitcoin Wallet: app folder at ${folder}`);
