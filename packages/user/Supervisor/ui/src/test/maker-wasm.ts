// `transaction-maker.wasm` for the tests: the module itself, built from this tree. A test that needs it is skipped
// only where it is neither named nor built; a build names it (the ctest entry `Supervisor-transaction-maker-test`
// of rust/CMakeLists.txt), and a named file that is not there fails the test.
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";

import { Maker } from "../host/maker";

const NAMED = process.env.TRANSACTION_MAKER_WASM;
export const MAKER_WASM = NAMED ?? resolve(import.meta.dirname, "../../../../target/wasm32-wasip1/release/transaction_maker.wasm");
export const makerBuilt = NAMED !== undefined || existsSync(MAKER_WASM);
export const compiledMaker = (): Promise<WebAssembly.Module> => WebAssembly.compile(readFileSync(MAKER_WASM));
export const realMaker = async (): Promise<Maker> => Maker.start(await compiledMaker());
