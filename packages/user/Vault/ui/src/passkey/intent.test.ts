// The vault's passkey page does a thing only for the very address Supervisor's
// sign-in page (or the vault's own page) said it was sending the visitor to
// (intent.ts; gofractally/psibase#2390).
import { describe, expect, it } from "vitest";

import { toB64Url } from "../enter/transport";
import { NOTED, intended, noteOf, readIntent, slotOf } from "./intent";

const raw = (o: object) => toB64Url(new TextEncoder().encode(JSON.stringify(o)));
const query = (o: Record<string, string>) => new URLSearchParams(o);
const SIGN_IN = "https://supervisor.net.test/sign-in.html?app=tokens2&path=%2F&pk_state=0123";

describe("the note of what the vault's passkey page is asked for", () => {
    const at = 1_000_000;
    const takeover = { do: "create", account: "alice-name", fresh: "1", return: SIGN_IN };
    const good = readIntent(noteOf(takeover, at));

    it("stands for the same address, for two minutes, and for nothing else", () => {
        expect(good).toBeDefined();
        expect(intended(good, query(takeover), at + 1000)).toBe(true);
        expect(intended(good, query({ ...takeover, account: "mallory1" }), at + 1000)).toBe(false);
        expect(intended(good, query({ ...takeover, do: "signup" }), at + 1000)).toBe(false);
        expect(intended(good, query(takeover), at + 120_001)).toBe(false);
        expect(intended(good, query(takeover), at - 1)).toBe(false);
        expect(intended(undefined, query(takeover), at)).toBe(false);
    });

    it("binds every flag: one dropped, added or changed is another address", () => {
        const { fresh: _dropped, ...withoutFresh } = takeover;
        // `fresh=1` dropped: the passkey made would REPLACE the account's own in the password manager.
        expect(intended(good, query(withoutFresh), at + 1)).toBe(false);
        expect(intended(good, query({ ...takeover, fresh: "0" }), at + 1)).toBe(false);
        expect(intended(good, query({ ...takeover, new: "1" }), at + 1)).toBe(false);
        expect(intended(good, query({ ...takeover, app: "evil", enter: "AAAA" }), at + 1)).toBe(false);
        expect(intended(good, query({ ...takeover, to: "AAAA" }), at + 1)).toBe(false);
        expect(intended(good, query({ ...takeover, ask: "1" }), at + 1)).toBe(false);
        expect(intended(good, query({ ...takeover, credential: "AAAA" }), at + 1)).toBe(false);
        // The way back: another page of the sign-in page's, or the same with another query.
        expect(intended(good, query({ ...takeover, return: SIGN_IN.replace("app=tokens2", "app=evil") }), at + 1)).toBe(false);
        expect(intended(good, query({ ...takeover, return: SIGN_IN.replace("pk_state=0123", "pk_state=4567") }), at + 1)).toBe(false);
        // A parameter nobody has thought of yet is bound too: the whole address is.
        expect(intended(good, query({ ...takeover, later: "1" }), at + 1)).toBe(false);
        // A name given twice (the page reads the first; the note was made of one).
        const twice = query(takeover);
        twice.append("fresh", "0");
        expect(intended(good, twice, at + 1)).toBe(false);
    });

    it("does not depend on the order the address lists its parameters in", () => {
        const reversed = new URLSearchParams([...query(takeover).entries()].reverse());
        expect(intended(good, reversed, at + 1)).toBe(true);
    });

    it("is made for using a passkey and for showing a key as for making one, each bound the same way", () => {
        const get = { do: "get", account: "alice-name", credential: "AAAA", return: SIGN_IN };
        const noted = readIntent(noteOf(get, at));
        expect(intended(noted, query(get), at + 1)).toBe(true);
        expect(intended(noted, query({ ...get, ask: "1" }), at + 1)).toBe(false);
        expect(intended(noted, query({ ...get, do: "export", owner: "0", active: "0" }), at + 1)).toBe(false);
        const shown = { do: "export", account: "alice-name", owner: "0", active: "3", return: SIGN_IN };
        const forKey = readIntent(noteOf(shown, at));
        expect(intended(forKey, query(shown), at + 1)).toBe(true);
        expect(intended(forKey, query({ ...shown, active: "2" }), at + 1)).toBe(false);
        expect(intended(forKey, query({ ...shown, account: "bob" }), at + 1)).toBe(false);
        expect([...NOTED].sort()).toEqual(["create", "export", "get"]);
    });

    it("is not made for anything else, or for what is not an address's parameters", () => {
        expect(noteOf({ do: "signup", account: "alice-name", return: SIGN_IN }, at)).toBeUndefined();
        expect(noteOf({ do: "vault", account: "alice-name" }, at)).toBeUndefined();
        expect(noteOf({ account: "alice-name" }, at)).toBeUndefined();
        expect(noteOf({ do: "create", account: 7 } as never, at)).toBeUndefined();
        expect(noteOf("do=create" as never, at)).toBeUndefined();
        expect(noteOf(null as never, at)).toBeUndefined();
    });

    it("is nothing where it is not a note, and an earlier form of it (which named only the account) is none", () => {
        for (const bad of [undefined, "", "not-base64url!", raw({ v: 1, do: "create", account: "alice-name", at: 1 }), raw({ v: 2, do: "create", at: 1 }), raw({ v: 2, do: "create", bind: 5, at: 1 }), raw([1])])
            expect(readIntent(bad)).toBeUndefined();
    });

    it("fits the slot it crosses in, whatever the address's length", () => {
        const long = noteOf({ ...takeover, enter: "A".repeat(1500), to: "B".repeat(1500) }, at);
        expect(long).toBeDefined();
        expect(long!.length).toBeLessThan(400);
    });

    it("waits under a name of its own address: two tabs on their way to the passkey page do not share a place", () => {
        const a = query({ do: "get", account: "alice-name", return: SIGN_IN });
        const b = query({ do: "get", account: "alice-name", return: SIGN_IN.replace("pk_state=0123", "pk_state=4567") });
        expect(slotOf(a)).not.toBe(slotOf(b));
        expect(slotOf(a)).toBe(slotOf(new URLSearchParams([...a.entries()].reverse())));
        // A name the node's route and transit.ts take for a slot: a letter, then letters and digits, 18 in all.
        for (const slot of [slotOf(a), slotOf(b)]) expect(slot).toMatch(/^[a-z][a-z0-9]{17}$/);
    });
});
