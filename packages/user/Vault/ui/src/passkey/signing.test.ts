import { afterEach, describe, expect, it, vi } from "vitest";

import { FILE_HEADS, fromHex, headOfCase } from "./new-form.testkit";
import { askHead } from "./signing";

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
