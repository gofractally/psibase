// The browser's side of the dock's door to an account's published keys (publish-roots-doors.ts): what it hands on of
// the account's record. THE CHECKER BESIDE THE KEY IS HANDED ON AS THE RECORD ANSWERED IT (gofractally/psibase#3275):
// this side puts no checker of its own where the record gave none, so that nothing is signed for such a key
// (publish-roots.test.ts).
import { afterEach, describe, expect, it, vi } from "vitest";

import { rootsDoors } from "./publish-roots-doors";

const DER = "3059301306072a8648ce3d020106082a8648ce3d030107034200" + "ab".repeat(32);

/** The doors, with a node whose auth service answers `active` as the key the account signs with. `asked`: the service each request went to. */
const withRecord = (active: unknown) => {
    const asked: string[] = [];
    vi.stubGlobal("fetch", async (input: RequestInfo | URL) => {
        const url = new URL(String(input));
        asked.push(`${url.hostname.split(".")[0]} ${url.pathname}`);
        return new Response(JSON.stringify({ data: { account: { active } } }), { status: 200 });
    });
    const doors = rootsDoors(
        "c0ffee",
        async () => "a-token",
        async () => ({ ok: false, code: "invalid-input", message: "not asked here" }),
    );
    return { doors, asked };
};

describe("the key an account signs with, as its record has it (`activeKey`)", () => {
    afterEach(() => vi.unstubAllGlobals());

    it("THE CHECKER IS THE ONE THE RECORD ANSWERED BESIDE THE KEY, whichever of the chain's checkers that is", async () => {
        for (const verifier of ["verify-sig", "verify-k1"]) {
            const w = withRecord({ key: DER, verifier });
            expect([await w.doors.activeKey("bob"), w.asked], verifier).toEqual([{ checker: verifier, der: DER }, ["auth-sig /graphql"]]);
        }
    });

    it("A RECORD THAT GIVES NO CHECKER BESIDE THE KEY: none is handed on; no checker of this side's own takes its place", async () => {
        for (const [active, checker] of [
            [{ key: DER }, undefined],
            [{ key: DER, verifier: null }, null],
            [{ key: DER, verifier: "" }, ""],
        ] as const) {
            const w = withRecord(active);
            expect(await w.doors.activeKey("bob"), JSON.stringify(active)).toEqual({ checker, der: DER });
        }
    });
});
