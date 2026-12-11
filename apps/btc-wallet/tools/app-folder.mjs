// Puts the folder to deploy together: node tools/app-folder.mjs <folder>
//
//   psibase.json           the manifest: the account, the site, what it depends on
//   profile.json           name, one line, category, links
//   terms-of-service.md
//   appstore/listing.md    the description the store shows
//   appstore/img/          the icon and the screenshots
//   site/                  what is served at the app's host
//     _spa  _csp           the site's two settings, as files
//
// The site's settings are FILES of the site; psibase.json repeats them so
// that the folder says what it is. They are written from psibase.json here,
// so the two cannot disagree (a deploy is refused when they do).
import { copyFileSync, cpSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [folder] = process.argv.slice(2);
const manifest = JSON.parse(readFileSync("psibase.json", "utf8"));

cpSync("site/dist", join(folder, "site"), { recursive: true });
if (manifest.site["single-page"]) writeFileSync(join(folder, "site", "_spa"), "");
if (manifest.site["content-policy"]) writeFileSync(join(folder, "site", "_csp"), manifest.site["content-policy"]);

for (const file of ["psibase.json", "profile.json", "terms-of-service.md"]) copyFileSync(file, join(folder, file));
cpSync("appstore", join(folder, "appstore"), { recursive: true });
