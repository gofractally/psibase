// The two contract numbers this host runs, held against the plugin library's own two where nothing is built: the
// library's source file is read for its two constants, and this host's oldest and newest are compared with them.
// (psicl has the two by linking the library; this host is TypeScript and has its own declaration, wasm-module.ts.)
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import { BUILT_FOR_NEWER, BUILT_FOR_OLDER, CONTRACT, contractRefusal } from "./wasm-module";

/** The plugin library's source, where its two contract numbers are declared. */
const LIBRARY = readFileSync(resolve(import.meta.dirname, "../../../../../../rust/psibase_client_plugin/src/lib.rs"), "utf8");
/** The number the library's source declares its constant `name` to be: one declaration, a plain number. */
const declared = (name: string): number => {
    const found = [...LIBRARY.matchAll(new RegExp(`^pub const ${name}: u32 = (\\d+);$`, "gm"))];
    expect(found.length, `the declarations of ${name}`).toBe(1);
    return Number(found[0][1]);
};
/** The contracts this host runs: each number, up to one past its newest, that it does not refuse. */
const run = Array.from({ length: CONTRACT + 2 }, (_, contract) => contract).filter((contract) => contractRefusal(contract) === undefined);

describe("the contracts this host runs are the plugin library's two", () => {
    it("the oldest it runs is the library's `CONTRACT`, the newest its `CONTRACT_STREAMS`, and one below and one above are refused in words", () => {
        const [oldest, newest] = [declared("CONTRACT"), declared("CONTRACT_STREAMS")];
        expect({ run, newest: CONTRACT, below: contractRefusal(oldest - 1), above: contractRefusal(newest + 1) }).toEqual({
            run: Array.from({ length: newest - oldest + 1 }, (_, i) => oldest + i),
            newest,
            below: BUILT_FOR_OLDER,
            above: BUILT_FOR_NEWER,
        });
    });
});
