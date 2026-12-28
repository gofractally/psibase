// @vitest-environment node
// THE READER OF THE CHAIN'S HEAD IS ONE ASKING (signing.ts `headReader`, `askHead`, `noNewPasskey`). The shared
// library's entry `./tapos`, which brings the reader, is a file of the page's own that is asked for when a sign-up
// that signs on this page starts, at the early check, before any passkey is asked for. A signing that follows waits
// for THAT asking and makes none of its own: a file that did not come can end the round at the check and nowhere
// later.
//
// THE ENTRY IS PLAYED: a file that does not come (asking for it fails, as a browser's asking does where the file is
// not answered), and each asking for it is counted. signing.ts is loaded anew for each case, so that none meets an
// asking another case made.
import { afterEach, describe, expect, it, vi } from "vitest";

import { FILE_HEADS, HOST_CHECKERS, fromHex } from "./new-form.testkit";

const ENTRY = "@psibase/common-lib/tapos";

/** signing.ts, loaded anew over an entry `./tapos` that does not come. `asked`: how often the entry was asked for, and what the node was asked. */
const withNoReader = async () => {
    const asked = { entry: 0, node: [] as string[] };
    vi.doMock(ENTRY, () => {
        asked.entry++;
        throw new TypeError("Failed to fetch dynamically imported module");
    });
    // (The node would answer a head, were it asked.)
    vi.stubGlobal("fetch", async (path: string) => {
        asked.node.push(path);
        return new Response(fromHex(FILE_HEADS[0].packed) as BodyInit);
    });
    vi.resetModules();
    return { asked, signing: await import("./signing") };
};
afterEach(() => {
    vi.doUnmock(ENTRY);
    vi.unstubAllGlobals();
});

describe("the reader of the chain's head is ONE asking (`headReader`)", () => {
    it("THE EARLY CHECK AND THE ASKING OF A HEAD WAIT FOR THE SAME ONE: where the reader did not come the check says `no-answer`, and a head asked after it fails by that asking; the file is not asked for again, and the node is not asked at all", async () => {
        const { asked, signing } = await withNoReader();
        const check = await signing.cannotSignHere(async () => HOST_CHECKERS, signing.headReader);
        const head = await signing.askHead().then(
            () => "a head",
            () => "no head",
        );
        expect([check, head, asked]).toEqual(["no-answer", "no head", { entry: 1, node: [] }]);
    });

    it("THE SIGN-IN PAGE'S ROAD ASKS FOR NO READER (`noNewPasskey`): it signs nothing on this page", async () => {
        const { asked, signing } = await withNoReader();
        expect([await signing.noNewPasskey(true, async () => HOST_CHECKERS), asked.entry]).toEqual([undefined, 0]);
    });
});
