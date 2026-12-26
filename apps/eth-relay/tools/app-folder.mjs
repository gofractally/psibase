// Puts the folder to deploy together: node tools/app-folder.mjs <package> <folder>
//
//   psibase.json               the manifest
//   profile.json               name, summary, category, links
//   terms-of-service.md
//   appstore/listing.md, img/  what the store shows
//   server/                    RUNS ON THE CHAIN
//     service.wasm             the code of the account      service.schema.json
//     query.wasm               the code of the account +1   query.schema.json
//     validate.wasm            the code of the account +255 validate.schema.json
//   client/client-plugin.wasm.br   the client plugin, fetched as /client/client-plugin.wasm
//
// The services and their schemas are taken OUT OF THE PACKAGE, so that the
// folder holds byte for byte the code `cargo psibase` built and the tests
// ran. Which file of the package goes where is said by psibase.json's
// `code`: "" is the account's own code, "+N" its sub-account's. Code under
// server/ is the module as compiled; the plugin is compressed with Brotli.
import { execFileSync } from "node:child_process";
import { copyFileSync, lstatSync, realpathSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { cp } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, sep } from "node:path";
import { brotliCompressSync, constants } from "node:zlib";

const [packageFile, folder] = process.argv.slice(2);

// Copy the checkout's file contents. Node 22's cpSync fast path can leave
// absolute links in the published folder even with dereference enabled.
const checkout = realpathSync("app") + sep;
function publishedFile(file) {
    const source = realpathSync(file);
    if (!source.startsWith(checkout) || !lstatSync(source).isFile())
        throw new Error("Expected a file in the app checkout: " + file);
    return source;
}
function siteEntry(file) {
    if (lstatSync(file).isSymbolicLink()) throw new Error("Unexpected link in site build: " + file);
    return true;
}

const app = JSON.parse(readFileSync(publishedFile("psibase.json"), "utf8"));
for (const part of ["server", "client"]) mkdirSync(join(folder, part), { recursive: true });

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

writeFileSync(
    join(folder, "client", "client-plugin.wasm.br"),
    brotliCompressSync(readFileSync("target/wasm32-wasip1/release/ethrelay_client_plugin.wasm"), {
        params: { [constants.BROTLI_PARAM_QUALITY]: 11, [constants.BROTLI_PARAM_LGWIN]: 22 },
    }),
);

for (const file of ["psibase.json", "profile.json", "terms-of-service.md"]) copyFileSync(publishedFile(file), join(folder, file));
await cp("appstore", join(folder, "appstore"), {
    recursive: true,
    dereference: true,
    filter(file) {
        if (!lstatSync(file).isDirectory()) publishedFile(file);
        return true;
    },
});
if (existsSync("site")) await cp("site", join(folder, "site"), { recursive: true, filter: siteEntry });
