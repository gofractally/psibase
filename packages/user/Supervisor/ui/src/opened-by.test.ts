// THE MARK THAT AN ACCOUNT SIGNS IN HERE WITH ITS SECRET KEY (opened-by.ts; gofractally/psibase#3310): its one writer,
// its one reader, and what the arriving account's record and the note of an arrival hold of it (arrived-list.ts).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { keepArrival, noteArrival, settleArrivals } from "./arrived-list";
import { openedBy, signsInBy } from "./opened-by";

const DEVICE = "psibase.accounts.v1";
const HINT = "psibase.has-passkey.v1";
const SESSION = "psibase.guest-session.v1";
const later = () => Math.floor(Date.now() / 1000) + 100;
const proof = () => ({ key: "3036", exp: later(), sig: "00" });
const accounts = () => (JSON.parse(window.localStorage.getItem(DEVICE) ?? "{}") as { accounts?: unknown[] }).accounts;
/** A new account's entry, as the arriving frame and the sign-in pages write it. */
const entry = (name: string, more: object) => ({ name, ownerSeq: "0", activeSeq: "0", held: true, ...more });

beforeEach(() => {
    window.localStorage.clear();
    document.cookie = "ARRIVED=; Path=/; Max-Age=0";
});
afterEach(() => vi.unstubAllGlobals());

describe("the one writer (`openedBy`): the id and its kind are written together", () => {
    it("a secret key's stand-in id is written WITH the mark", () => {
        expect(openedBy({ name: "kay" }, "stand-in", true)).toEqual({ name: "kay", credentialId: "stand-in", byKey: true });
    });
    it("a passkey's id is written with no mark", () => {
        expect(openedBy({ name: "pat" }, "passkey-id", false)).toEqual({ name: "pat", credentialId: "passkey-id" });
    });
    it("A PASSKEY THAT LATER OPENS THE SAME ACCOUNT TAKES THE MARK AWAY, and the stand-in id with it", () => {
        expect(openedBy({ name: "kay", credentialId: "stand-in", byKey: true as const }, "passkey-id", false)).toEqual({ name: "kay", credentialId: "passkey-id" });
    });
    it("everything else of the entry is as it was", () => {
        expect(openedBy({ name: "kay", held: false, signedOut: true, credentialId: "old" }, "stand-in", true)).toEqual({ name: "kay", held: false, signedOut: true, credentialId: "stand-in", byKey: true });
    });
});

describe("the one reader (`signsInBy`): how the account signs in on this browser", () => {
    it("WITH ITS KEY where the mark is there", () => {
        expect(signsInBy({ credentialId: "stand-in", byKey: true })).toBe("key");
    });
    it("with a passkey this browser knows where an id is noted and no mark", () => {
        expect(signsInBy({ credentialId: "passkey-id" })).toBe("passkey");
    });
    it("UNKNOWN where nothing is noted of what opened it, and for an account that is not listed", () => {
        expect([signsInBy({}), signsInBy(undefined)]).toEqual(["unknown", "unknown"]);
    });
});

describe("an account that ARRIVES from a sign-up on the vault's page is recorded with the kind of its id (arrived-list.ts)", () => {
    it("MADE WITH ITS SECRET KEY, the frame's storage being the sign-in pages' own: the entry has the mark, and the stand-in id is NOT noted as this browser's passkey", () => {
        keepArrival({ app: "home", account: "kay", credentialId: "stand-in", byKey: true }, false, true);
        expect(accounts()).toEqual([entry("kay", { credentialId: "stand-in", byKey: true })]);
        expect(window.localStorage.getItem(HINT)).toBeNull();
    });
    it("MADE WITH A PASSKEY: the entry has the id and no mark, and the id is this browser's passkey, as before", () => {
        keepArrival({ app: "home", account: "pat", credentialId: "passkey-id", byKey: false }, false, true);
        expect(accounts()).toEqual([entry("pat", { credentialId: "passkey-id" })]);
        expect(window.localStorage.getItem(HINT)).toBe("passkey-id");
    });
    it("KEPT APART UNDER THE DOCK'S PAGE: recorded there with the mark too", () => {
        keepArrival({ app: "home", account: "kay", credentialId: "stand-in", byKey: true }, true, true);
        expect(accounts()).toEqual([entry("kay", { credentialId: "stand-in", byKey: true })]);
    });
    it("NOTED FOR THE SIGN-IN PAGES (the frame's storage is kept apart): the kind travels in the note, and the page that takes it up records the mark", async () => {
        vi.stubGlobal("fetch", async () => ({ ok: true, json: async () => ({ access_token: "token-of-the-guest", guest: "g", exp: later() }) }));
        noteArrival({ app: "shop", account: "kay", credentialId: "stand-in", byKey: true, proof: proof() });
        await settleArrivals("/guest-login");
        expect(accounts()).toEqual([entry("kay", { credentialId: "stand-in", byKey: true })]);
        expect(window.localStorage.getItem(HINT)).toBeNull();
        // (The guest's session is kept as before, with the id it came from: nothing reads that id as a passkey's.)
        expect(JSON.parse(window.localStorage.getItem(SESSION)!).credentialId).toBe("stand-in");
    });
    it("a passkey's note is taken up with no mark, and a note whose kind is neither true nor false is no note", async () => {
        vi.stubGlobal("fetch", async () => ({ ok: false }));
        noteArrival({ app: "shop", account: "pat", credentialId: "passkey-id", byKey: false });
        noteArrival({ app: "chat", account: "odd", credentialId: "x", byKey: "yes" as unknown as boolean });
        await settleArrivals("/guest-login");
        expect(accounts()).toEqual([entry("pat", { credentialId: "passkey-id" })]);
    });
    it("a passkey's hint is left alone by a key account that arrives after it", () => {
        keepArrival({ app: "home", account: "pat", credentialId: "passkey-id", byKey: false }, false, true);
        keepArrival({ app: "home", account: "kay", credentialId: "stand-in", byKey: true }, false, true);
        expect(window.localStorage.getItem(HINT)).toBe("passkey-id");
    });
});
