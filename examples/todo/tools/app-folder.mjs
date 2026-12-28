// Puts the folder to deploy together: node tools/app-folder.mjs <package> <account> <folder>
//
// The folder is laid out by where each wasm runs:
//
//   psibase.json               what the folder is (the manifest)
//   profile.json               the app's name, one line about it, its links
//   terms-of-service.md
//   appstore/listing.md        the store's description
//   server/                    RUNS ON THE CHAIN
//     todo.wasm                the service: the code of the account
//     todo.schema.json         its schema: actions, events, tables
//     todo-query.wasm          the query service: the code of the account +1
//     todo-query.schema.json
//   client/
//     client-plugin.wasm.br    the client plugin, fetched as /client/client-plugin.wasm
//   cli/
//     cli.wasm.br              the terminal view, fetched as /cli/cli.wasm
//   site/                      the pages
//     index.html  style.css    the project's site/, as it is
//     app.js                   the page's script, made from ui/src/todo.ts
//     _csp                     the site's content policy, on one line
//
// A code file is named for the project (todo), then its kind. The names are
// written ONCE, in psibase.json's `code`, with the account each file is the
// code of: "" is the account's own code, "+1" its query service's. This
// script reads them there and writes no name of its own.
//
// The two services and their schemas are taken OUT OF THE PACKAGE, so that
// the folder holds byte for byte the code `cargo psibase` built and the
// tests ran. Code under server/ is the module as compiled (compressed code
// is not deployed yet); the plugin and the terminal view are compressed
// with Brotli, which every client that fetches them decodes.
import { execFileSync } from "node:child_process";
import { copyFileSync, cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { brotliCompressSync, constants } from "node:zlib";

const [packageFile, account, folder] = process.argv.slice(2);
const app = JSON.parse(readFileSync("psibase.json", "utf8"));
for (const part of ["server", "client", "cli", "site", "appstore"]) mkdirSync(join(folder, part), { recursive: true });

// A package is a zip file. The services are in it by account name; the
// code of `<account>+1` is at `service/<account>/1.wasm`. Beside each wasm
// is a .json that holds, among other things, the service's schema, which
// `cargo psibase` made when it built that service. The schema goes beside
// the wasm in the folder, as text with a fixed layout (two-space indent,
// the members in the order the build wrote them).
const unpacked = mkdtempSync(join(tmpdir(), "todo-package-"));
execFileSync("unzip", ["-q", packageFile, "-d", unpacked]);
for (const [file, sub] of Object.entries(app.code)) {
    const inPackage = sub === "" ? account : join(account, sub.slice(1));
    copyFileSync(join(unpacked, "service", `${inPackage}.wasm`), join(folder, file));
    const info = JSON.parse(readFileSync(join(unpacked, "service", `${inPackage}.json`), "utf8"));
    if (!info.schema) throw new Error(`the package has no schema for ${inPackage}`);
    writeFileSync(join(folder, file.replace(/\.wasm$/, ".schema.json")), JSON.stringify(info.schema, null, 2) + "\n");
}
rmSync(unpacked, { recursive: true });

// The client plugin and the terminal view, compressed. A file stored as
// `<name>.br` is asked for as `<name>` and sent with `Content-Encoding: br`.
const compressed = (from, to) =>
    writeFileSync(to, brotliCompressSync(readFileSync(from), { params: { [constants.BROTLI_PARAM_QUALITY]: 11, [constants.BROTLI_PARAM_LGWIN]: 22 } }));
compressed("target/wasm32-wasip1/release/todo_client_plugin.wasm", join(folder, "client", "client-plugin.wasm.br"));
compressed("target/wasm32-unknown-unknown/release/todo_cli.wasm", join(folder, "cli", "cli.wasm.br"));

// The pages: the project's site/ as it is, and beside it the page's script.
// The script is named app.js in every app's folder, whatever file it was
// made from. The page (site/index.html, the shell) names the script by the
// file it is made from, once; in the folder that line names ./app.js.
cpSync("site", join(folder, "site"), { recursive: true });
copyFileSync("ui/dist/todo.js", join(folder, "site", "app.js"));
const made_from = '<script type="module" src="/ui/src/todo.ts"></script>';
const shell = readFileSync("site/index.html", "utf8");
if (shell.split(made_from).length !== 2) throw new Error(`site/index.html is to name the page's script once, as ${made_from}`);
writeFileSync(join(folder, "site", "index.html"), shell.replace(made_from, '<script type="module" src="./app.js"></script>'));

// The site's settings are FILES of the pages folder. psibase.json repeats
// the content policy so that the folder says what it is; the file `_csp`
// is what the node reads. Written from psibase.json here, so the two
// cannot disagree (a deploy is refused when they do). Single-page mode
// would be a file `_spa`.
writeFileSync(join(folder, "site", "_csp"), app.site["content-policy"]);

copyFileSync("psibase.json", join(folder, "psibase.json"));
copyFileSync("profile.json", join(folder, "profile.json"));
copyFileSync("terms-of-service.md", join(folder, "terms-of-service.md"));
cpSync("appstore", join(folder, "appstore"), { recursive: true });
