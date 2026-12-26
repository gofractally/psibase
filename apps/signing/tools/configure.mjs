// Writes .cargo/config.toml, which says where the psibase crates are. Run
// by ./build.sh before anything is compiled; it changes nothing when the
// file already says the same.
//
// The psibase crates are not on crates.io in the version this app needs, so
// each is taken from a checkout: $PSIBASE_SRC, or the repository this
// directory is inside of. The checkout must have been configured with
// CMake once (that is what fetches external/psio).
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const source = resolve(process.env.PSIBASE_SRC ?? join(root, "..", ".."));
const crates = {
    psibase: "rust/psibase",
    psibase_macros: "rust/psibase_macros",
    psibase_service: "rust/psibase_service",
    psio: "external/psio/rust/psio",
    // The provider's daemon checks a request's proof with the relay's own
    // checks (offchain/daemon/src/proof.rs).
    "relay-core": "packages/user/Relay/core",
    "merkle-core": "packages/user/Merkle/core",
};
for (const path of Object.values(crates)) {
    if (!existsSync(join(source, path, "Cargo.toml"))) {
        console.error(`configure: ${join(source, path)} is not there.\nSet PSIBASE_SRC to a psibase checkout that has been configured with CMake.`);
        process.exit(1);
    }
}
const config =
    `# Written by tools/configure.mjs. Do not edit; do not commit.\n` +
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
