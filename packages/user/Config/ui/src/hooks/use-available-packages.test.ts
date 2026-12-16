// @vitest-environment happy-dom
//
// What the Packages page takes as the handle of a package a source offers.
//
// THE FAULT THIS HOLDS OFF: the handle an index states (`ipfs`, a content id as text) is read as other bytes than
// the 36 the chain records for the same file (its text taken as hex, the index's `sha256` taken for it, the
// prefix dropped): every installed package then reads as changed, or none does.
import { describe, expect, it, vi } from "vitest";

import { offeredFromIndex } from "./use-available-packages";

vi.mock("@/lib/get-sources", () => ({ getSources: async () => [] }));

const entry = (ipfs: string) => ({
    name: "Home",
    version: "0.29.0",
    scope: "network",
    description: "",
    depends: [],
    accounts: [],
    services: [],
    exports: [],
    file: "Home.psi",
    sha256: "1fc5d253afbcfa513e578376426755539827de93ebb93944a6966de00daa8c2b",
    ipfs,
});

describe("a package index's entries, as the Packages page reads them", () => {
    it("the handle is the 36 bytes of the content id the index states as `ipfs`", () => {
        // (packages/user/Ipfs/vectors/vectors.json, the file of 1000 bytes: a raw leaf, whose digest is the
        // SHA-256 of the bytes.)
        const [offered] = offeredFromIndex([entry("bafkreia7yxjfhl547jit4v4dozbgovkttat55e7lxe4ujjuwnxqa3kumfm")]);
        const digest = "1fc5d253afbcfa513e578376426755539827de93ebb93944a6966de00daa8c2b";
        expect([...offered.handle]).toEqual([1, 0x55, 0x12, 32, ...digest.match(/../g)!.map((pair) => parseInt(pair, 16))]);
        expect(offered.file).toBe("Home.psi");
        expect("ipfs" in offered).toBe(false);
    });
    it("an index that states something else than a content id is refused, with the file named", () => {
        for (const text of ["", "1fc5d253afbcfa513e578376426755539827de93ebb93944a6966de00daa8c2b", "bafkreia7yxjfhl547jit4v4dozbgovkttat55e7lxe4ujjuwnxqa3kumf"])
            expect(() => offeredFromIndex([entry(text)])).toThrow(/Home\.psi: that is not a content id/);
    });
    it("an entry without `ipfs` is not an entry", () => {
        const { ipfs: _, ...without } = entry("b");
        expect(() => offeredFromIndex([without])).toThrow();
    });
});
