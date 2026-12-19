// Writes .cargo/config.toml, which says where the psibase crates are, and
// client-plugin/wallet-schema.bin, the schema the wallet's client plugin
// publishes. Run by ./build.sh before anything is compiled; it changes
// nothing when the files already say the same.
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
    psibase_client_plugin: "rust/psibase_client_plugin",
    psio: "external/psio/rust/psio",
    // `pql_query!`: the plugin's query of the wallet's plugin is prepared
    // when the plugin is built.
    "psio-pql-macros": "external/psio/rust/psio-pql-macros",
};
// The schema the wallet's client plugin publishes, which the plugin's
// query of what the bridge holds for an account is prepared against.
const walletSchema = "packages/user/Tokens/client-plugin/api/schema.bin";
if (!existsSync(join(source, walletSchema))) {
    console.error(`configure: ${join(source, walletSchema)} is not there.\nSet PSIBASE_SRC to a psibase checkout whose wallet answers live queries.`);
    process.exit(1);
}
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
// The wallet's schema, beside the plugin: `pql_query!` reads a file named
// from the crate's own directory.
const schemaCopy = join(root, "client-plugin", "wallet-schema.bin");
const schema = readFileSync(join(source, walletSchema));
if (!existsSync(schemaCopy) || !readFileSync(schemaCopy).equals(schema)) {
    writeFileSync(schemaCopy, schema);
    console.log(`configure: the wallet's schema from ${source}`);
}
