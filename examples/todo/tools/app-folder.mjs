// Puts the folder to deploy together: node tools/app-folder.mjs <package> <account> <folder>
//
//   app.json              what the folder is
//   service.wasm.br       the service, compressed (Brotli)
//   query.wasm.br         the query service: the account +1
//   client-plugin.wasm    the client plugin
//   cli.wasm              the terminal view
//   site/...              the page
//
// The two services are taken OUT OF THE PACKAGE, so that the folder holds
// byte for byte the code `cargo psibase` built and tested.
import { execFileSync } from "node:child_process";
import { copyFileSync, cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { brotliCompressSync, constants } from "node:zlib";

const [packageFile, account, folder] = process.argv.slice(2);

// A package is a zip file. The services are in it by account name; the
// code of `<account>+1` is at `service/<account>/1.wasm`.
const unpacked = mkdtempSync(join(tmpdir(), "todo-package-"));
execFileSync("unzip", ["-q", packageFile, "-d", unpacked]);
const compressed = (wasm) =>
    brotliCompressSync(readFileSync(wasm), { params: { [constants.BROTLI_PARAM_QUALITY]: 11 } });
writeFileSync(join(folder, "service.wasm.br"), compressed(join(unpacked, "service", `${account}.wasm`)));
writeFileSync(join(folder, "query.wasm.br"), compressed(join(unpacked, "service", account, "1.wasm")));
rmSync(unpacked, { recursive: true });

// The site, without the two wasm files: in the folder they stand beside it.
cpSync("site/dist", join(folder, "site"), {
    recursive: true,
    filter: (path) => !path.endsWith(".wasm"),
});
copyFileSync("site/dist/client-plugin.wasm", join(folder, "client-plugin.wasm"));
copyFileSync("site/dist/cli.view.wasm", join(folder, "cli.wasm"));
copyFileSync("app.json", join(folder, "app.json"));
