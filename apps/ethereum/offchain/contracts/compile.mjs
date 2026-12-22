// Compiles the vault with the Solidity compiler's own JavaScript build, and
// nothing from npm:
//
//   node compile.mjs <soljson.js>            prints the build record
//   node compile.mjs <soljson.js> --check    exit 0 when EthVault.json's
//                                            bytecode and runtime are what
//                                            the compiler makes of EthVault.sol
//
// <soljson.js> is soljson-v0.8.30+commit.73712a01.js from
// https://binaries.soliditylang.org/bin/ (sha256
// 81475c98b6d2094a821fd9d7b6278556d8095ccc23e0b8a1029b1c08a89cd4b2, as that
// site's list.json says). Keep the download in a folder of its own.
//
// The record printed has `compiler`, `settings`, `abi`, `bytecode` and
// `runtime` as EthVault.json has them; `runtimeKeccak` is added by hand from
// `cargo run -- runtime-keccak` in ../fixtures (the README says how).
import { createRequire } from "node:module";
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const [soljsonPath, flag] = process.argv.slice(2);
if (!soljsonPath) {
    console.error("usage: node compile.mjs <soljson.js> [--check]");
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
const source = readFileSync(join(here, "EthVault.sol"), "utf8");
const out = JSON.parse(compile(JSON.stringify({ language: "Solidity", sources: { "EthVault.sol": { content: source } }, settings }), 0, 0));
for (const said of out.errors ?? []) console.error(said.formattedMessage);
if ((out.errors ?? []).some((said) => said.severity === "error")) process.exit(1);
const made = out.contracts["EthVault.sol"].EthVault;
const record = { compiler, settings, abi: made.abi, bytecode: `0x${made.evm.bytecode.object}`, runtime: `0x${made.evm.deployedBytecode.object}` };

if (flag === "--check") {
    const kept = JSON.parse(readFileSync(join(here, "EthVault.json"), "utf8"));
    const differs = ["compiler", "bytecode", "runtime"].filter((member) => kept[member] !== record[member]);
    if (differs.length) {
        console.error(`EthVault.json is not what ${compiler} makes of EthVault.sol: ${differs.join(", ")} differ`);
        process.exit(1);
    }
    console.log(`EthVault.json is what ${compiler} makes of EthVault.sol`);
} else {
    console.log(JSON.stringify(record, null, 2));
}
