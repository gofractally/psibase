// Puts the folder to deploy together: node tools/app-folder.mjs <package> <folder>
//
//   psibase.json  profile.json  terms-of-service.md  appstore/
//   server/                    RUNS ON THE CHAIN
//     eth.wasm                 the code of the account      eth.schema.json
//     eth-query.wasm           the code of the account +1   eth-query.schema.json
//                              (named in psibase.json's `code`: this script reads them there)
//   client/client-plugin.wasm.br   the client plugin, fetched as /client/client-plugin.wasm
//   cli/cli.wasm.br                the terminal view, fetched as /cli/cli.wasm
//   site/                      the page (site/dist as built), and its two settings (_spa, _csp)
//
// The services and their schemas are taken OUT OF THE PACKAGE, so that the
// folder holds byte for byte the code `cargo psibase` built and the tests
// ran. Code under server/ is the module as compiled; the plugin and the
// terminal view are compressed with Brotli. The site's settings are FILES
// of the site, written from psibase.json here so that the two cannot
// disagree.
import { execFileSync } from "node:child_process";
import { copyFileSync, cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { brotliCompressSync, constants } from "node:zlib";

const [packageFile, folder] = process.argv.slice(2);
const app = JSON.parse(readFileSync("psibase.json", "utf8"));
for (const part of ["server", "client", "cli"]) mkdirSync(join(folder, part), { recursive: true });

const unpacked = mkdtempSync(join(tmpdir(), "app-package-"));
execFileSync("unzip", ["-q", packageFile, "-d", unpacked]);
for (const [file, sub] of Object.entries(app.code ?? {})) {
    const inPackage = sub === "" ? app.account : join(app.account, sub.slice(1));
    copyFileSync(join(unpacked, "service", `${inPackage}.wasm`), join(folder, file));
    const info = JSON.parse(readFileSync(join(unpacked, "service", `${inPackage}.json`), "utf8"));
    if (!info.schema) throw new Error(`the package has no schema for ${inPackage}`);
    writeFileSync(join(folder, file.replace(/\.wasm$/, ".schema.json")), JSON.stringify(info.schema, null, 2) + "\n");
}
rmSync(unpacked, { recursive: true });

const compressed = (from, to) =>
    writeFileSync(to, brotliCompressSync(readFileSync(from), { params: { [constants.BROTLI_PARAM_QUALITY]: 11, [constants.BROTLI_PARAM_LGWIN]: 22 } }));
compressed("target/wasm32-wasip1/release/ethereum_client_plugin.wasm", join(folder, "client", "client-plugin.wasm.br"));
compressed("target/wasm32-unknown-unknown/release/ethereum_cli_view.wasm", join(folder, "cli", "cli.wasm.br"));

cpSync("site/dist", join(folder, "site"), { recursive: true });
if (app.site["single-page"]) writeFileSync(join(folder, "site", "_spa"), "");
writeFileSync(join(folder, "site", "_csp"), app.site["content-policy"]);

for (const file of ["psibase.json", "profile.json", "terms-of-service.md"]) copyFileSync(file, join(folder, file));
cpSync("appstore", join(folder, "appstore"), { recursive: true });
