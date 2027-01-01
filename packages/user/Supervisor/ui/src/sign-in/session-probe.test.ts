// WHETHER THE NODE STILL HONOURS A SESSION, AS THE SIGN-IN PAGE ASKS IT (./session-probe.ts).
//
// What is played is the browser's `fetch`: the request as it leaves, and the node's answer as a status with a body,
// or no answer at all. The request is held to the branding service's own bytes, and the two statuses the service's
// file states for this request on a chain that makes visitors sign in (to a guest's token, and to no token at all)
// are taken from the file too: all of it is read from the tree when the test runs (../test/held-name.ts).
import { beforeEach, describe, expect, it, vi } from "vitest";

import { heldName, hex } from "../test/held-name";
import { sessionAccepted } from "./session-probe";

const ADDRESS = "https://branding.psibase.localhost/pql";

/** Each request as it left: address, method, content type, who asks, body (bytes as hex, text as it is). */
let asked: unknown[][];
/** What the node answers with: a status and a body, or a failure of the request itself. */
let node: { status: number; body: Uint8Array } | Error;

beforeEach(() => {
    window.location.href = "https://supervisor.psibase.localhost/";
    asked = [];
    node = { status: heldName.gated.guest, body: heldName.unset.answer() };
    vi.stubGlobal("fetch", async (input: RequestInfo | URL, init?: RequestInit) => {
        const headers = (init?.headers ?? {}) as Record<string, string>;
        asked.push([String(input), init?.method, headers["Content-Type"], headers.Authorization, init?.body instanceof Uint8Array ? hex(init.body) : init?.body]);
        if (node instanceof Error) throw node;
        const { status, body } = node;
        return { ok: status >= 200 && status < 300, status, arrayBuffer: async () => body.slice().buffer };
    });
});

describe("the sign-in page's question whether the node still honours a session (`sessionAccepted`)", () => {
    it("THE FILE'S REQUEST FOR THE NETWORK'S NAME, BYTE FOR BYTE, POSTed once to the branding service's `/pql` as a prepared query, under the session's token", async () => {
        await sessionAccepted({ token: "s3ssion-t0k" });
        expect(asked).toEqual([[ADDRESS, "POST", "application/x-pql", "Bearer s3ssion-t0k", heldName.request]]);
    });

    it("ANSWERED AS THE FILE STATES A GUEST'S TOKEN IS, with the file's answer: the session is honoured", async () => {
        expect(await sessionAccepted({ token: "s3ssion-t0k" })).toBe(true);
    });

    it("ANSWERED AS THE FILE STATES NO TOKEN AT ALL IS (the gate's refusal): the session is NOT honoured", async () => {
        node = { status: heldName.gated.nobody, body: new TextEncoder().encode('{"error":"sign-in required"}') };
        expect(await sessionAccepted({ token: "s3ssion-t0k" })).toBe(false);
    });

    it.each([
        ["403, a refusal that is not the gate's", 403],
        ["404, a network with nobody to answer at that host", 404],
        ["500, a service whose run failed", 500],
        ["503, a node that is not ready", 503],
    ])("ANSWERED %s: nothing is said against the session, and it is honoured", async (_what, status) => {
        node = { status, body: new Uint8Array(0) };
        expect(await sessionAccepted({ token: "s3ssion-t0k" })).toBe(true);
    });

    it("NOT ANSWERED AT ALL (the request fails): nothing is said against the session, and it is honoured", async () => {
        node = new TypeError("Failed to fetch");
        expect(await sessionAccepted({ token: "s3ssion-t0k" })).toBe(true);
    });
});
