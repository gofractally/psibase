// Reads psibase.json and brings the few places that cannot read it themselves
// in step with it. Run by ./build.sh before anything is compiled; it changes
// nothing when everything already agrees.
//
// WHY THIS EXISTS. The account the app runs as is written ONCE, in psibase.json.
// Almost everything learns it when it runs: the client plugin and the views
// are told by their host, and the page is told by its own address. Two kinds
// lines need it when they are COMPILED, and cannot read a file:
// `#[psibase::service(name = "...")]`, of the service and of the query
// service, takes only a text written there. Both lines end with the comment
// `ACCOUNT`. This script rewrites the quoted name on exactly those lines and
// refuses to go on if it does not find both.
//
// The name matters: a service opens its tables under the name compiled into
// it, so its code runs only as that account.
//
// It also writes .cargo/config.toml, which says where the psibase crates
// are (see README.md, "What a project outside the repository needs").

import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const fail = (text) => {
    console.error(`configure: ${text}`);
    process.exit(1);
};

// ---- the account ----------------------------------------------------------

const app = JSON.parse(readFileSync(join(root, "psibase.json"), "utf8"));
const account = app.account;
// An account name: lower-case letters, digits and hyphens, starting with a
// letter, at most 18 characters. (The chain has the last word: a few longer
// or rarer names exist. This catches typing mistakes early.)
if (typeof account !== "string" || !/^[a-z][a-z0-9-]{0,17}$/.test(account)) {
    fail(`"account" in psibase.json must be an account name (a-z, 0-9, -; at most 18 characters), not ${JSON.stringify(account)}`);
}

// file, what follows the name on the line, how many such lines there are
const places = [
    ["service/src/lib.rs", "", 1],
    ["query/src/lib.rs", "+1", 1],
];
// `name = "todo"`, on a line that ends with the marker.
const line = /^(.*\bname = ")([a-z0-9+-]+)(".*\/\/ ACCOUNT\b.*)$/;

for (const [file, suffix, expected] of places) {
    const path = join(root, file);
    const before = readFileSync(path, "utf8");
    let found = 0;
    const after = before
        .split("\n")
        .map((text) => {
            const match = line.exec(text);
            if (!match) return text;
            found += 1;
            return `${match[1]}${account}${suffix}${match[3]}`;
        })
        .join("\n");
    if (found !== expected) {
        fail(`${file}: expected ${expected} line marked ACCOUNT, found ${found}. Was the marker removed?`);
    }
    if (after !== before) {
        writeFileSync(path, after);
        console.log(`configure: ${file} now names ${account}${suffix}`);
    }
}

// ---- where the psibase crates are -----------------------------------------

// $PSIBASE_SRC, or the repository this directory is inside of, if it is.
const source = resolve(process.env.PSIBASE_SRC ?? join(root, "..", ".."));
const crates = {
    psibase: "rust/psibase",
    psibase_macros: "rust/psibase_macros",
    psibase_service: "rust/psibase_service",
    psibase_client_plugin: "rust/psibase_client_plugin",
    // Fetched into the checkout when the checkout is configured with CMake.
    psio: "external/psio/rust/psio",
};
for (const path of Object.values(crates)) {
    if (!existsSync(join(source, path, "Cargo.toml"))) {
        fail(
            `${join(source, path)} is not there.\n` +
                `Set PSIBASE_SRC to a psibase checkout that has been configured with CMake (README.md, "Before you start").`,
        );
    }
}
const config =
    `# Written by tools/configure.mjs. Do not edit; do not commit.\n` +
    `# The psibase crates are not on crates.io in the version this app needs,\n` +
    `# so each is taken from a checkout: ${source}\n` +
    `[patch.crates-io]\n` +
    Object.entries(crates)
        .map(([name, path]) => `${name} = { path = ${JSON.stringify(join(source, path))} }\n`)
        .join("");
const configPath = join(root, ".cargo", "config.toml");
mkdirSync(dirname(configPath), { recursive: true });
if (!existsSync(configPath) || readFileSync(configPath, "utf8") !== config) {
    writeFileSync(configPath, config);
    console.log(`configure: psibase crates from ${source}`);
}

// The account, for build.sh.
console.log(`account=${account}`);
