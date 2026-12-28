// WHOSE DATA THE VAULT IS ASKED TO SEAL OR OPEN (./seal.ts): the refusals the supervisor makes itself.
import { CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";
import { describe, expect, it } from "vitest";

import { SEAL_CAP, SEALED_CAP, sealAnswer, sealWhose } from "./seal";

const hex = (n: number) => "ab".repeat(n);
const ask = (more: Record<string, unknown> = {}) => ({ action: "seal" as const, name: "preferences", data: hex(4), as: "alice", ...more });

describe("a page that is told a role and the person's sealed data", () => {
    // FAULT CAUGHT: the refusal in a role rests on the request's `as` naming another account than the person: a page
    // in a role that names the PERSON (it may know the name from elsewhere) has their data sealed or opened.
    it("is refused in the words, whatever account the request names, before anything of it is read", () => {
        const words = { ok: false, code: "refused", message: "Keys are not available while acting as team" };
        for (const action of ["seal", "unseal"] as const)
            for (const as of ["alice", "team", undefined])
                expect(sealWhose("home", { app: "forum", shell: "home" }, "alice", { action, name: "prefs", data: "00", as }, "team"), `${action} as ${as}`).toEqual(words);
        // (Told nobody else: the person's page, as ever.)
        expect(sealWhose("home", { app: "forum", shell: "home" }, "alice", { action: "seal", name: "prefs", data: "00", as: "alice" })).toMatchObject({ ok: true, account: "alice" });
    });
});

describe("whose data a seal request is for", () => {
    it("is the app of the origin that posted, for the account the host runs as", () => {
        expect(sealWhose("forum", { app: "forum" }, "alice", ask())).toEqual({ ok: true, op: "ks/seal", account: "alice", app: "forum", name: "preferences", data: hex(4) });
        expect(sealWhose("forum", { app: "forum" }, "alice", ask({ action: "unseal" }))).toMatchObject({ ok: true, op: "ks/open", app: "forum" });
    });

    it("A PAGE CANNOT NAME ANOTHER APP: a field that names one changes nothing", () => {
        const got = sealWhose("forum", { app: "forum" }, "alice", { ...ask(), app: "home", service: "home", view: "home" } as never);
        expect(got).toMatchObject({ ok: true, app: "forum" });
    });

    it("a channel that is another app's than its origin's, not made as the dock's, is refused", () => {
        expect(sealWhose("forum", { app: "home" }, "alice", ask())).toMatchObject({ ok: false, code: "refused" });
        expect(sealWhose("forum", { app: "home", shell: "home" }, "alice", ask())).toMatchObject({ ok: false, code: "refused" });
    });

    it("in the dock: the app the dock named for the frame it made; the dock's own channel is the dock's", () => {
        expect(sealWhose("home", { app: "forum", shell: "home" }, "alice", ask())).toMatchObject({ ok: true, app: "forum" });
        expect(sealWhose("home", { app: "home" }, "alice", ask())).toMatchObject({ ok: true, app: "home" });
    });

    it("the terminal page is given nothing: at its own address, as a view of an app it names, or in the dock", () => {
        expect(sealWhose("cli", { app: "cli", shell: "cli" }, "alice", ask())).toMatchObject({ ok: false, code: "refused" });
        expect(sealWhose("cli", { app: "forum", shell: "cli" }, "alice", ask())).toMatchObject({ ok: false, code: "refused" });
        expect(sealWhose("home", { app: "forum", shell: "home", terminal: true }, "alice", ask())).toMatchObject({ ok: false, code: "refused" });
    });

    it("THE WRONG ACCOUNT: another than the host runs as, nobody signed in, or none said", () => {
        expect(sealWhose("forum", { app: "forum" }, "alice", ask({ as: "bob" }))).toMatchObject({ ok: false, code: "another-account" });
        expect(sealWhose("forum", { app: "forum" }, "", ask())).toMatchObject({ ok: false, code: "another-account" });
        expect(sealWhose("forum", { app: "forum" }, undefined, ask())).toMatchObject({ ok: false, code: "another-account" });
        expect(sealWhose("forum", { app: "forum" }, "alice", ask({ as: undefined }))).toMatchObject({ ok: false, code: "another-account" });
    });

    it("a name that is not one, and data that is not bytes", () => {
        for (const name of ["", "../x", "A", "a/b", "a".repeat(65), 7, undefined]) expect(sealWhose("forum", { app: "forum" }, "alice", ask({ name }))).toMatchObject({ ok: false, code: "refused" });
        for (const data of ["abc", "zz", "AB", 7, undefined, ["ab"]]) expect(sealWhose("forum", { app: "forum" }, "alice", ask({ data }))).toMatchObject({ ok: false, code: "refused" });
        expect(sealWhose("forum", { app: "forum" }, "alice", ask({ data: "" }))).toMatchObject({ ok: true });
    });

    it("OVER THE CAP: not carried to the vault at all", () => {
        expect(sealWhose("forum", { app: "forum" }, "alice", ask({ data: hex(SEAL_CAP) }))).toMatchObject({ ok: true });
        expect(sealWhose("forum", { app: "forum" }, "alice", ask({ data: hex(SEAL_CAP + 1) }))).toMatchObject({ ok: false, code: "refused" });
        expect(sealWhose("forum", { app: "forum" }, "alice", ask({ action: "unseal", data: hex(SEALED_CAP) }))).toMatchObject({ ok: true });
        expect(sealWhose("forum", { app: "forum" }, "alice", ask({ action: "unseal", data: hex(SEALED_CAP + 1) }))).toMatchObject({ ok: false, code: "refused" });
    });
});

describe("the page's answer from the vault's", () => {
    it("the bytes, of the call that was made", () => {
        expect(sealAnswer("ks/seal", { ok: true, value: { sealed: "00ff" } })).toEqual({ ok: true, data: "00ff" });
        expect(sealAnswer("ks/open", { ok: true, value: { data: "00ff" } })).toEqual({ ok: true, data: "00ff" });
        expect(sealAnswer("ks/open", { ok: true, value: { sealed: "00ff" } })).toMatchObject({ ok: false, code: "unavailable" });
        expect(sealAnswer("ks/seal", { ok: true, value: { sealed: "xyz" } })).toMatchObject({ ok: false, code: "unavailable" });
    });

    it("LOCKED is said as locked (and so is a frame kept apart that holds no key of the account)", () => {
        expect(sealAnswer("ks/open", { ok: false, code: "locked", message: "the vault is locked" })).toMatchObject({ ok: false, code: "locked" });
        expect(sealAnswer("ks/seal", { ok: false, code: "no-key" })).toMatchObject({ ok: false, code: "locked" });
    });

    it("TAMPERED DATA, or another app's, account's or name's: refused, and the vault's own words are not passed on", () => {
        const got = sealAnswer("ks/open", { ok: false, code: "invalid-input", message: "SECRET-LOOKING DETAIL" });
        expect(got).toMatchObject({ ok: false, code: "refused" });
        expect(JSON.stringify(got)).not.toContain("SECRET");
    });

    it("no vault to ask", () => {
        expect(sealAnswer("ks/seal", { ok: false, code: "unavailable" })).toMatchObject({ ok: false, code: "unavailable" });
        expect(sealAnswer("ks/seal", { ok: false })).toMatchObject({ ok: false, code: "unavailable" });
    });
});

describe("binary Vault requests", () => {
    it("accepts a binary envelope at the frame before dispatch to Vault", () => {
        for (const action of ["seal", "unseal"]) {
            const request = { ...ask(), type: CLIENT_PLUGIN_REQUEST, channel: "dock", id: 1, action };
            expect(isClientPluginRequest({ ...request, data: Uint8Array.of(0, 255) })).toBe(true);
            expect(isClientPluginRequest({ ...request, data: [0, 255] })).toBe(false);
            expect(isClientPluginRequest({ ...request, data: Uint8Array.of(1).buffer })).toBe(false);
        }
    });

    it("preserves view bounds and applies origin, role, size and result checks", () => {
        const data = new Uint8Array([100, 0, 255, 90]).subarray(1, 3);
        const request = { ...ask(), data };
        const channel = {app: "forum"};
        expect(sealWhose("forum", channel, "alice", request)).toMatchObject({ok: true, data: Uint8Array.of(0, 255)});
        expect(sealWhose("forum", channel, "alice", request, "org").ok).toBe(false);
        expect(sealWhose("forum", channel, "alice", {...request, data: new Uint8Array(SEAL_CAP + 1)}).ok).toBe(false);
        expect(sealAnswer("ks/open", {ok: true, value: {data}})).toEqual({ok: true, data});
        expect(sealAnswer("ks/open", {ok: true, value: {data: [0, 255]}}).ok).toBe(false);
    });
});
