// Puts the folder to deploy together: node tools/app-folder.mjs <package> <folder>
//
//   psibase.json               the manifest
//   profile.json               name, summary, category, links
//   terms-of-service.md
//   appstore/listing.md, img/  what the store shows
//   server/                    RUNS ON THE CHAIN
//     signhash.wasm            the code of the account      signhash.schema.json
//     signhash-query.wasm      the code of the account +1   signhash-query.schema.json
//
// The services and their schemas are taken OUT OF THE PACKAGE, so that the
// folder holds byte for byte the code `cargo psibase` built and the tests
// ran. Which file of the package goes where is said by psibase.json's
// `code`: "" is the account's own code, "+N" its sub-account's.
import { execFileSync } from "node:child_process";
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [packageFile, folder] = process.argv.slice(2);
const app = JSON.parse(readFileSync("psibase.json", "utf8"));
mkdirSync(join(folder, "server"), { recursive: true });

const unpacked = mkdtempSync(join(tmpdir(), "app-package-"));
execFileSync("unzip", ["-q", packageFile, "-d", unpacked]);
for (const [file, sub] of Object.entries(app.code ?? {})) {
    // In a package: service/<account>.wasm, and service/<account>/<N>.wasm for +N.
    const inPackage = sub === "" ? app.account : join(app.account, sub.slice(1));
    copyFileSync(join(unpacked, "service", `${inPackage}.wasm`), join(folder, file));
    const info = JSON.parse(readFileSync(join(unpacked, "service", `${inPackage}.json`), "utf8"));
    if (!info.schema) throw new Error(`the package has no schema for ${inPackage}`);
    writeFileSync(join(folder, file.replace(/\.wasm$/, ".schema.json")), JSON.stringify(info.schema, null, 2) + "\n");
}
rmSync(unpacked, { recursive: true });

for (const file of ["psibase.json", "profile.json", "terms-of-service.md"]) copyFileSync(file, join(folder, file));
cpSync("appstore", join(folder, "appstore"), { recursive: true });
if (existsSync("site")) cpSync("site", join(folder, "site"), { recursive: true });
