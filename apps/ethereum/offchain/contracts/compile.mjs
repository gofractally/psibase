// Compiles a contract of this folder with the Solidity compiler's own
// JavaScript build, and nothing from npm:
//
//   node compile.mjs <soljson.js> [<Name>]           prints <Name>'s build record (default: EthVault)
//   node compile.mjs <soljson.js> --check [<Name>]   exit 0 when <Name>.json's bytecode and runtime are
//                                                    what the compiler makes of <Name>.sol; with no name,
//                                                    every contract of the folder is checked
//
// The contracts: EthVault (the bridge's vault), and the two TEST coins the
// development node deploys (TestCoin, TetherLike: ../devnode).
//
// <soljson.js> is soljson-v0.8.30+commit.73712a01.js from
// https://binaries.soliditylang.org/bin/ (sha256
// 81475c98b6d2094a821fd9d7b6278556d8095ccc23e0b8a1029b1c08a89cd4b2, as that
// site's list.json says). Keep the download in a folder of its own.
//
// The record printed has `compiler`, `settings`, `abi`, `bytecode` and
// `runtime` as <Name>.json has them. For the vault, `runtimeKeccak` is added
// by hand from `cargo run -- runtime-keccak` in ../fixtures (the README says
// how); the coins have none (nothing is bound to their code's hash).
import { createRequire } from "node:module";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const soljsonPath = args.shift();
const check = args[0] === "--check" ? Boolean(args.shift()) : false;
const named = args.shift();
if (!soljsonPath || args.length || (named !== undefined && !/^[A-Za-z][A-Za-z0-9]*$/.test(named))) {
    console.error("usage: node compile.mjs <soljson.js> [--check] [<Name>]");
    process.exit(2);
}
const soljson = createRequire(import.meta.url)(resolve(soljsonPath));
const compile = soljson.cwrap("solidity_compile", "string", ["string", "number", "number"]);
const compiler = soljson.cwrap("solidity_version", "string", [])();
const settings = {
    evmVersion: "shanghai",
    optimizer: { enabled: true, runs: 200 },
    metadata: { bytecodeHash: "none" },
    outputSelection: { "*": { "*": ["abi", "evm.bytecode.object", "evm.deployedBytecode.object"] } },
};

/** What the compiler makes of <name>.sol: its build record. */
const recordOf = (name) => {
    const source = readFileSync(join(here, `${name}.sol`), "utf8");
    const out = JSON.parse(compile(JSON.stringify({ language: "Solidity", sources: { [`${name}.sol`]: { content: source } }, settings }), 0, 0));
    for (const said of out.errors ?? []) console.error(said.formattedMessage);
    if ((out.errors ?? []).some((said) => said.severity === "error")) process.exit(1);
    const made = out.contracts[`${name}.sol`][name];
    return { compiler, settings, abi: made.abi, bytecode: `0x${made.evm.bytecode.object}`, runtime: `0x${made.evm.deployedBytecode.object}` };
};

if (check) {
    const names = named
        ? [named]
        : readdirSync(here)
              .filter((file) => file.endsWith(".sol"))
              .map((file) => file.slice(0, -4))
              .sort();
    let failed = false;
    for (const name of names) {
        const record = recordOf(name);
        const kept = JSON.parse(readFileSync(join(here, `${name}.json`), "utf8"));
        const differs = ["compiler", "bytecode", "runtime"].filter((member) => kept[member] !== record[member]);
        if (differs.length) {
            console.error(`${name}.json is not what ${compiler} makes of ${name}.sol: ${differs.join(", ")} differ`);
            failed = true;
        } else console.log(`${name}.json is what ${compiler} makes of ${name}.sol`);
    }
    if (failed) process.exit(1);
} else {
    console.log(JSON.stringify(recordOf(named ?? "EthVault"), null, 2));
}
