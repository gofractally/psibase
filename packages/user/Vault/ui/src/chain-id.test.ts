// WHICH CHAIN THIS IS (session.ts `chainId`): asked of the vault's own host, and KEPT ONCE IT WAS ANSWERED.
//
// It was kept whatever came of it. A page or a frame of the vault's whose first question fell into a moment with no
// network, or met a node that did not answer yet, kept that failure for the document's life: whatever needs the
// chain's id there (a vault's state, whether a key is kept, a signature) failed until the document was loaded anew,
// however long the network had been back.
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const CHAIN = bytesToHex(Uint8Array.from({ length: 32 }, (_, i) => i + 1));

/** How often the network was asked. */
let asked = 0;
let session: typeof import("./session");
/** The network answers which chain this is. */
const answers = () =>
    vi.stubGlobal("fetch", async () => {
        ++asked;
        return new Response(JSON.stringify(CHAIN));
    });
/** No network: every request fails as a browser's does off-line. */
const offline = () =>
    vi.stubGlobal("fetch", async () => {
        ++asked;
        throw new TypeError("Failed to fetch");
    });
/** The node is there and does not answer the question. */
const refuses = (status: number) =>
    vi.stubGlobal("fetch", async () => {
        ++asked;
        return new Response("", { status });
    });
/** A document of the vault's, its modules loaded anew, with a network that answers. */
beforeEach(async () => {
    asked = 0;
    vi.resetModules();
    answers();
    session = await import("./session");
});
afterEach(() => {
    vi.unstubAllGlobals();
});

describe("which chain this is (`chainId`)", () => {
    it("AN ANSWER IS KEPT for the document's life: the network is asked once, however often it is called and by however many at once", async () => {
        await Promise.all([session.chainId(), session.chainId()]);
        await session.chainId();
        expect(asked).toBe(1);
    });

    it("A QUESTION THAT FAILED IS NOT KEPT: asked with no network it fails, and asked again in the same document once the network is back it is answered", async () => {
        offline();
        await expect(session.chainId()).rejects.toThrow("Failed to fetch");
        answers();
        await expect(session.chainId().then(bytesToHex)).resolves.toBe(CHAIN);
    });

    it("NOR IS AN ANSWER THAT IS NONE: a node that does not answer the question (503) fails it in the vault's words, and the next call asks again", async () => {
        refuses(503);
        await expect(session.chainId()).rejects.toThrow("The network could not be asked which it is.");
        answers();
        await expect(session.chainId().then(bytesToHex)).resolves.toBe(CHAIN);
    });

    it("THOSE WHO ASK WHILE A QUESTION IS ON ITS WAY SHARE IT, a failure too: each of them is told, and the network was asked once", async () => {
        offline();
        const told = await Promise.allSettled([session.chainId(), session.chainId()]);
        expect(told.map((one) => one.status)).toEqual(["rejected", "rejected"]);
        expect(asked).toBe(1);
    });
});
