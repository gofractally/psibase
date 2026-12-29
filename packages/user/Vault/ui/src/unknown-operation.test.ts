// A REQUEST BY A NAME THE VAULT HAS NO OPERATION FOR, and `derive-secret` among them (2026-12-22: the operation that
// handed an app's code bytes derived from a sub-seed the vault keeps for that app is gone; no secret leaves the
// vault by a request). Held here: such a request is refused, and one named `derive-secret` is refused in exactly the same
// words, by both ways a request about an app's keys reaches the vault: Supervisor saying the app itself asks, and
// Supervisor's host asking for the app's client plugin (`ks/own`).
//
// The store is the real one over a stand-in for the browser's database (the kit's, with the host's cookie jar); the
// vault is opened by the real function with what a passkey's secret makes, as passkey/ops.ts opens it.
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeJar } from "./browser.testkit";
import { accountNumber } from "./derive";
import { fakeDatabase } from "./fake-database";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { openVault } from "./vault.testkit";

const CHAIN = new Uint8Array(32).fill(7);

let answer: typeof import("./answer").answer;
beforeEach(async () => {
    vi.resetModules();
    vi.stubGlobal("indexedDB", fakeDatabase());
    vi.stubGlobal("document", fakeJar().document());
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(CHAIN))));
    const w: Record<string, unknown> = {};
    w.top = w;
    vi.stubGlobal("window", w);
    const session = await import("./session");
    const store = await import("./store");
    answer = (await import("./answer")).answer;
    // alice1's vault, made with what was found to be the account's, and open: what is refused below is refused for
    // the request's name and nothing else.
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(0x2a));
    const n = accountNumber("alice1");
    await openVault(session, store, "alice1", vaultWrapKey(CHAIN, root, n), new Uint8Array(16).fill(0x2a), { derived: vaultSecretOf(CHAIN, root, n), foundOwn: true });
});
afterEach(() => vi.unstubAllGlobals());

/** What a request is answered: what the vault said, or its refusal as the one who asked gets it. */
const said = (service: string, account: string, request: Record<string, unknown>) =>
    answer(service, account, request as never).then(
        (value) => ({ answered: value }),
        (e: { code?: unknown; message?: unknown; detail?: unknown }) => ({ code: e.code, message: e.message, detail: e.detail }),
    );

/** What the removed operation was asked with: a sub-seed kept for the app, a label, a length. */
const ASKED = { seed: "bitcoin", label: "x", length: 32 };

describe("a request by a name the vault has no operation for", () => {
    it("from an app is refused as an unknown operation, and `derive-secret` is refused in the same words: no bytes are answered", async () => {
        const unknown = await said("notes", "alice1", { op: "no-such-operation", ...ASKED });
        expect(unknown).toEqual({ code: "invalid-input", message: "unknown operation", detail: undefined });
        expect(await said("notes", "alice1", { op: "derive-secret", ...ASKED })).toEqual(unknown);
    });

    it("from the host for an app's client plugin is refused as no request about the app's keys, and `derive-secret` is refused in the same words", async () => {
        const own = (request: Record<string, unknown>) => said("host", "host", { op: "ks/own", account: "alice1", app: "notes", request });
        const unknown = await own({ op: "no-such-operation", ...ASKED });
        expect(unknown).toEqual({ code: "invalid-input", message: "not a request about an app's own keys", detail: undefined });
        expect(await own({ op: "derive-secret", ...ASKED })).toEqual(unknown);
    });
});
