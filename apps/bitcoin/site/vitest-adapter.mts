import { readFileSync } from "node:fs";
import { join } from "node:path";
import * as vitest from "vitest";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
export default new Uint8Array(readFileSync(require.resolve("@bitcoindevkit/bdk-wallet-web/bitcoindevkit_bg.wasm")));
export const vi = vitest.vi;

export const suite = () => vitest;
export const fixture = (name: string) =>
    new Uint8Array(readFileSync(join(__dirname, "tests", "fixtures", name + ".bin")));
export const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");
