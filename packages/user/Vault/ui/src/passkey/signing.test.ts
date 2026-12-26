import { afterEach, describe, expect, it, vi } from "vitest";

import { accountNumber } from "./account-keys";
import { FILE_HEADS, HOST_CHECKERS, fromHex, headOfCase, idOfCode, packCheckers, toHex } from "./new-form.testkit";
import { askCheckers, askHead, claimChecker } from "./signing";

// THE SIGNING HEAD AS THE PAGE ASKS FOR IT (doc/consensus/claims.md, section 8): `GET /common/tapos/head` answers
// 67 packed bytes; the cases are those of doc/consensus/vectors/signed-transaction.json, read from the file.
describe("the node's signing head, asked by the page", () => {
    /** A node that answers `bytes` with `status`; `asked`: what each asking was made with. */
    const node = (bytes: Uint8Array, status = 200, asked: unknown[][] = []) =>
        vi.stubGlobal("fetch", async (...args: unknown[]) => {
            asked.push(args);
            return { ok: status >= 200 && status < 300, status, arrayBuffer: async () => Uint8Array.from(bytes).buffer };
        });
    afterEach(() => vi.unstubAllGlobals());

    for (const c of FILE_HEADS)
        it(`reads ${c.name} from the 67 bytes the node answers`, async () => {
            node(fromHex(c.packed));
            expect(await askHead()).toEqual(headOfCase(c));
        });

    it("asks this page's own host, once, and never a cache", async () => {
        const asked: unknown[][] = [];
        node(fromHex(FILE_HEADS[0].packed), 200, asked);
        await askHead();
        expect(asked).toEqual([["/common/tapos/head", { cache: "no-store" }]]);
    });

    it("says in its own words that the network did not answer, with the status (404: a chain with no head yet)", async () => {
        node(new TextEncoder().encode("Not Found"), 404);
        await expect(askHead()).rejects.toThrow("the network did not say where its chain is (404)");
    });

    it("takes no answer that is a byte short of a head", async () => {
        node(fromHex(FILE_HEADS[0].packed).slice(0, 66));
        await expect(askHead()).rejects.toThrow("not a packed signing head");
    });

    it("takes no answer that has a byte after the head", async () => {
        node(Uint8Array.of(...fromHex(FILE_HEADS[0].packed), 0));
        await expect(askHead()).rejects.toThrow("not a packed signing head");
    });
});

// WHICH CODE CHECKS A KEY NOW, AS THE PAGE ASKS FOR IT (gofractally/psibase#3275): `GET /common/checkers` of this
// page's own host, read with the shared library's reader (common-lib checkers.ts, held to its own vector file). The
// answers here are packed with psio's records (new-form.testkit.ts), another packer than that reader.
describe("which code checks a key now, asked by the page", () => {
    /** A host that answers `bytes` with `status`, as bytes; `asked`: what each asking was made with. */
    const host = (bytes: Uint8Array, status = 200, asked: unknown[][] = []) =>
        vi.stubGlobal("fetch", async (...args: unknown[]) => {
            asked.push(args);
            return new Response(bytes as BodyInit, { status, headers: { "Content-Type": "application/octet-stream" } });
        });
    afterEach(() => vi.unstubAllGlobals());

    it("reads the host's list, entry by entry in its order, from the bytes it answers; asked of this page's own host, once, and never a cache", async () => {
        const asked: unknown[][] = [];
        host(packCheckers(HOST_CHECKERS), 200, asked);
        expect((await askCheckers()).map((c) => [c.account, toHex(c.codeId)])).toEqual(HOST_CHECKERS.map((c) => [c.account, toHex(c.codeId)]));
        expect(asked).toEqual([["/common/checkers", { cache: "no-store" }]]);
    });

    it("says in the library's words that the host did not answer: no such path (404), and any other status", async () => {
        host(new TextEncoder().encode("Not Found"), 404);
        await expect(askCheckers()).rejects.toThrow(/^this network does not say which code checks a key$/);
        host(packCheckers(HOST_CHECKERS), 502);
        await expect(askCheckers()).rejects.toThrow(/^the network did not say which code checks a key \(502\)$/);
    });

    it("takes no answer that is a byte short of a list", async () => {
        host(packCheckers(HOST_CHECKERS).slice(0, -1));
        await expect(askCheckers()).rejects.toThrow("not a packed list of checkers");
    });
});

describe("the 8 bytes by which a claim names the checker of a key no auth service has stored", () => {
    it("are the id, in the host's list, of the DEFAULT CHECKER ACCOUNT of the key's type: verify-k1 for secp256k1, verify-r1 for P-256", () => {
        expect(toHex(claimChecker(HOST_CHECKERS, "secp256k1"))).toBe(toHex(idOfCode("the code verify-k1 holds")));
        expect(toHex(claimChecker(HOST_CHECKERS, "secp256r1"))).toBe(toHex(idOfCode("the code verify-r1 holds")));
    });

    it("where the list has no entry for that account nothing stands in for it: neither another entry's id nor the account's number", () => {
        // (A chain whose list names verify-k1 and verify-r1 and no checker of P-384 keys; and a chain with no key checker.)
        expect(() => claimChecker(HOST_CHECKERS, "secp384r1")).toThrow(/^this chain cannot check that type of key$/);
        expect(() => claimChecker([], "secp256k1")).toThrow(/^this chain cannot check that type of key$/);
        expect(() => claimChecker([{ account: accountNumber("verify-k1") + 1n, codeId: idOfCode("another's") }], "secp256k1")).toThrow(/^this chain cannot check that type of key$/);
    });
});
