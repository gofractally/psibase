import { afterEach, describe, expect, it, vi } from "vitest";
import { packSignedTransaction, packTransaction } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { requireDockForSubmit } from "./origin";
import { submitProved } from "./proved";
import { pushPreparedBytes } from "../sign-in/context";

vi.mock("../sign-in/context", () => ({pushPreparedBytes: vi.fn()}));

const home = "https://home.net.example:8443";
const node = "https://transact.net.example:8443";
const tx = packTransaction({
    tapos: {expiration: 50n, refBlockIndex: 1, flags: 0, claimBudget: 100},
    actions: [{sender: 1n, service: 2n, method: 3n, rawData: Uint8Array.of(4)}],
    claims: [{verifier: new Uint8Array(32), rawData: Uint8Array.of(1)}],
});
const proof = () => packSignedTransaction(tx, [new Uint8Array(64)]).slice();
const post = vi.mocked(pushPreparedBytes);

afterEach(() => {
    vi.unstubAllGlobals();
    post.mockReset();
});

describe("the browser submission boundary", () => {
    it("accepts the host of the top-level Home on this network only", () => {
        const top = {};
        const child = {origin: "https://supervisor.net.example:8443", top, parent: top};
        vi.stubGlobal("window", child);
        expect(() => requireDockForSubmit(home)).not.toThrow();
        for (const other of ["https://example.net.example:8443", "http://home.net.example:8443", "https://home.net.example", "null"])
            expect(() => requireDockForSubmit(other)).toThrow();
        child.parent = {};
        expect(() => requireDockForSubmit(home)).toThrow();
    });
    it("refuses incomplete or out-of-bounds submissions before transmission", async () => {
        for (const invalid of [new Uint8Array(16385), proof().subarray(1), "signed",
            packSignedTransaction(tx, []).slice(), packSignedTransaction(tx, [new Uint8Array()]).slice()])
            await expect(submitProved(node, "example", invalid, "alice")).rejects.toThrow();
        expect(post).not.toHaveBeenCalled();
    });
    it("hands the same bytes and attribution to the log and only reports an applied block", async () => {
        const signed = proof();
        for (const [level, outcome, applied] of [
            ["queued", "ok", false], ["block", "trial_failed", false], ["block", "ok", true], ["final", "ok", true],
        ] as const) {
            post.mockResolvedValueOnce(Response.json({level, outcome}));
            expect(await submitProved(node, "example", signed, "alice")).toMatchObject({status: 200, applied});
            expect(post).toHaveBeenLastCalledWith(node, signed, "example", "alice");
        }
    });
    it("keeps the node's refusal, bounded to the same length as an application error", async () => {
        post.mockResolvedValueOnce(new Response("transaction has expired\n", {status: 500}));
        expect(await submitProved(node, "example", proof())).toEqual({status: 500, applied: false, error: "transaction has expired"});
        post.mockResolvedValueOnce(new Response("x".repeat(1025), {status: 403}));
        expect(await submitProved(node, "example", proof())).toEqual({status: 403, applied: false, error: "x".repeat(1024)});
        post.mockResolvedValueOnce(Response.json({outcome: "trial_failed", error: "No balance"}));
        expect(await submitProved(node, "example", proof())).toEqual({status: 200, applied: false, error: "No balance"});
    });
});
