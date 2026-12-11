// Puts the folder to deploy together: node tools/app-folder.mjs <package> <account> <folder>
//
//   app.json                 what the folder is
//   service.wasm             the service: the code of the account
//   query.wasm               the query service: the code of the account +1
//   site/                    what is served at the app's host
//     index.html  style.css  todo.js
//     client-plugin.wasm     the client plugin, fetched as /client-plugin.wasm
//     cli.view.wasm          the terminal view, fetched as /cli.view.wasm
//     _csp                   the site's content policy, on one line
//   profile.json             the app's profile, as the app store lists it
//   terms-of-service.md      its terms of service, shown by the store
//   appstore/                its listing: listing.md, img/icon.svg, img/screenshot-<n>.png
//
// The two services are taken OUT OF THE PACKAGE, so that the folder holds
// byte for byte the code `cargo psibase` built and the tests ran.
import { execFileSync } from "node:child_process";
import { copyFileSync, cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [packageFile, account, folder] = process.argv.slice(2);
const app = JSON.parse(readFileSync("app.json", "utf8"));

// A package is a zip file. The services are in it by account name; the
// code of `<account>+1` is at `service/<account>/1.wasm`.
const unpacked = mkdtempSync(join(tmpdir(), "todo-package-"));
execFileSync("unzip", ["-q", packageFile, "-d", unpacked]);
copyFileSync(join(unpacked, "service", `${account}.wasm`), join(folder, "service.wasm"));
copyFileSync(join(unpacked, "service", account, "1.wasm"), join(folder, "query.wasm"));
rmSync(unpacked, { recursive: true });

// The site: the page, and the two wasm files a client fetches from it.
cpSync("site/dist", join(folder, "site"), { recursive: true });

// The site's settings are FILES of the site. app.json repeats the content
// policy so that the folder says what it is; the file `_csp` is what the
// node reads. Written from app.json here, so the two cannot disagree (a
// deploy is refused when they do). Single-page mode would be a file `_spa`.
writeFileSync(join(folder, "site", "_csp"), app.site["content-policy"]);

copyFileSync("app.json", join(folder, "app.json"));

// The app's listing in the app store: its profile, and the folder
// `appstore` (the description, the icon, the screenshots). Deploy does
// nothing with them; `psibase files list` reads profile.json.
copyFileSync("profile.json", join(folder, "profile.json"));
copyFileSync("terms-of-service.md", join(folder, "terms-of-service.md"));
cpSync("appstore", join(folder, "appstore"), { recursive: true });
