// What the switching page leaves for the sign-in page when it sends a
// visit on (sign-in/switch-sent.ts; gofractally/psibase#2390): good once,
// for the app and account it names, for a short while.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { RELOGIN_STATE, noteSent, noteTakeover, reloginParams, takeRelogin, takeReloginNote, takeSent, takeTakeover } from "./switch-sent";

describe("a visit the switching page sent on to the sign-in page", () => {
    beforeEach(() => window.sessionStorage.clear());

    it("is nothing where the switching page left nothing", () => {
        expect(takeSent("tokens", "bob")).toBeUndefined();
    });

    it("says whether the visitor said yes, once", () => {
        noteSent("tokens", "bob", true);
        expect(takeSent("tokens", "bob")).toEqual({ confirmed: true });
        expect(takeSent("tokens", "bob")).toBeUndefined();
        noteSent("tokens", "bob", false);
        expect(takeSent("tokens", "bob")).toEqual({ confirmed: false });
    });

    it("is for the app and the account it names, and is gone once looked at for another", () => {
        noteSent("tokens", "bob", true);
        expect(takeSent("btcwallet", "bob")).toBeUndefined();
        expect(takeSent("tokens", "bob")).toBeUndefined();
        noteSent("tokens", "bob", true);
        expect(takeSent("tokens", "carol")).toBeUndefined();
    });

    it("does not stand for long, and something else under its name is not it", () => {
        vi.useFakeTimers();
        try {
            noteSent("tokens", "bob", true);
            vi.advanceTimersByTime(31_000);
            expect(takeSent("tokens", "bob")).toBeUndefined();
        } finally {
            vi.useRealTimers();
        }
        window.sessionStorage.setItem("psibase.switch.sent.v1", "not json");
        expect(takeSent("tokens", "bob")).toBeUndefined();
        window.sessionStorage.setItem("psibase.switch.sent.v1", JSON.stringify({ app: "tokens", account: "bob", confirmed: "yes", at: Date.now() }));
        expect(takeSent("tokens", "bob")).toEqual({ confirmed: false });
    });
});

// (gofractally/psibase#3359: which arrival the note is for is decided by a value the address carries, and by no clock.)
describe("the note that this page sends itself to log an account in again, and the value its address carries", () => {
    const KEY = "psibase.sign-in.relogin.v1";
    /** The page sends itself to log alice in again, into tokens: the note is left; the value its address carries. */
    const sent = (): string => reloginParams("tokens", "alice-name")[RELOGIN_STATE] ?? "";

    beforeEach(() => window.sessionStorage.clear());
    afterEach(() => {
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
        vi.useRealTimers();
    });

    it("THE ADDRESS IS GIVEN the account and the note's value (`relogin_state`): 16 bytes of the browser's own making in hex, a new one for each note", () => {
        const made = vi.spyOn(crypto, "getRandomValues");
        const given = Array.from({ length: 8 }, () => reloginParams("tokens", "alice-name"));
        expect(given.map((params) => [Object.keys(params), params.relogin, /^[0-9a-f]{32}$/.test(params.relogin_state ?? "")])).toEqual(Array(8).fill([["relogin", "relogin_state"], "alice-name", true]));
        expect(new Set(given.map((params) => params.relogin_state)).size).toBe(8);
        expect(made.mock.calls.map(([into]) => (into as Uint8Array).length)).toEqual(Array(8).fill(16));
    });

    it("THE ARRIVAL THAT CARRIES THE NOTE'S VALUE is this page's own, ONCE: the note is taken out", () => {
        const value = sent();
        expect([takeRelogin("tokens", "alice-name", value), takeRelogin("tokens", "alice-name", value), window.sessionStorage.getItem(KEY)]).toEqual([true, false, null]);
    });

    it("AN ADDRESS ANYBODY ELSE WROTE, for the same app and account, is NOT this page's own although the note waits: it carries no value, an earlier note's, a made-up one, or what is no value. And the note is gone all the same", () => {
        const earlier = sent();
        for (const said of [undefined, null, "", earlier, "0".repeat(32), 7, true]) {
            const value = sent();
            expect([takeRelogin("tokens", "alice-name", said), takeRelogin("tokens", "alice-name", value)], String(said)).toEqual([false, false]);
        }
        // (And the note's own value with one character less, one more, its last one another, or as a list of one.)
        for (const change of [(value: string) => value.slice(1), (value: string) => `${value}0`, (value: string) => value.replace(/.$/, (last) => (last === "0" ? "1" : "0")), (value: string) => [value]]) {
            const value = sent();
            expect(takeRelogin("tokens", "alice-name", change(value)), String(change)).toBe(false);
        }
    });

    it("is for the app and the account it names: its value does not stand for another app or another account", () => {
        const forAccount = takeRelogin("tokens", "mallory1", sent());
        const forApp = takeRelogin("exchange", "alice-name", sent());
        expect([forAccount, forApp]).toEqual([false, false]);
    });

    it("NO CLOCK DECIDES IT: the note stands for its own arrival however long that takes", () => {
        vi.useFakeTimers({ toFake: ["Date"] });
        const value = sent();
        vi.setSystemTime(Date.now() + 24 * 60 * 60 * 1000);
        expect(takeRelogin("tokens", "alice-name", value)).toBe(true);
    });

    it("A NOTE THAT HOLDS NO VALUE (one left before notes had them, or something else under its name) is nobody's: no address is honoured by it", () => {
        const at = Date.now();
        const tries: [unknown, unknown][] = [
            [{ app: "tokens", account: "alice-name", at }, undefined],
            [{ app: "tokens", account: "alice-name", at }, ""],
            [{ app: "tokens", account: "alice-name", value: "" }, ""],
            [{ app: "tokens", account: "alice-name", value: "tokens" }, "tokens"],
            [{ app: "tokens", account: "alice-name", value: 7 }, 7],
            ["tokens", "tokens"],
            [null, null],
        ];
        for (const [held, said] of tries) {
            window.sessionStorage.setItem(KEY, JSON.stringify(held));
            expect([takeRelogin("tokens", "alice-name", said), window.sessionStorage.getItem(KEY)], JSON.stringify(held)).toEqual([false, null]);
        }
        window.sessionStorage.setItem(KEY, "not json");
        expect(takeRelogin("tokens", "alice-name", "0".repeat(32))).toBe(false);
    });

    it("WHERE THE TAB KEEPS NOTHING the address is given the name alone: the page still goes, and that arrival is nobody's", () => {
        const no = () => {
            throw new Error("no storage");
        };
        vi.stubGlobal("sessionStorage", { getItem: no, setItem: no, removeItem: no });
        expect([reloginParams("tokens", "alice-name"), takeRelogin("tokens", "alice-name", undefined)]).toEqual([{ relogin: "alice-name" }, false]);
    });

    // WHETHER A PERSON PRESSED FOR THE LOG-IN THE NOTE IS LEFT FOR (the accounts' row "Continue as <name>", where the
    // vault holds no key for the account: account.ts `enter`). The log-in that follows is then theirs, and only then
    // is the vault's own page told that the account is their choice for the app (main.ts `signIn`). The word is in the
    // note, where only this origin writes, and in no address.
    it("THE NOTE SAYS A PRESS ONLY WHERE A PRESS WROTE IT, and the address is given nothing of it: the name and the value, as ever", () => {
        const pressed = reloginParams("tokens", "alice-name", true);
        expect(Object.keys(pressed)).toEqual(["relogin", "relogin_state"]);
        expect(takeReloginNote("tokens", "alice-name", pressed[RELOGIN_STATE])).toEqual({ pressed: true });
        const byItself = reloginParams("tokens", "alice-name");
        expect(Object.keys(byItself)).toEqual(["relogin", "relogin_state"]);
        expect(takeReloginNote("tokens", "alice-name", byItself[RELOGIN_STATE])).toEqual({ pressed: false });
        const saidNot = reloginParams("tokens", "alice-name", false);
        expect(takeReloginNote("tokens", "alice-name", saidNot[RELOGIN_STATE])).toEqual({ pressed: false });
    });

    it("THE WORD IS THE ARRIVAL'S OWN, ONCE: the same arrival a second time gets nothing; and an arrival that is not this page's own (no value, a made-up one) gets no note and no word, and the note is gone", () => {
        const value = reloginParams("tokens", "alice-name", true)[RELOGIN_STATE];
        expect([takeReloginNote("tokens", "alice-name", value), takeReloginNote("tokens", "alice-name", value), window.sessionStorage.getItem(KEY)]).toEqual([{ pressed: true }, undefined, null]);
        for (const said of [undefined, "", "0".repeat(32)]) {
            const own = reloginParams("tokens", "alice-name", true)[RELOGIN_STATE];
            expect([takeReloginNote("tokens", "alice-name", said), takeReloginNote("tokens", "alice-name", own)], String(said)).toEqual([undefined, undefined]);
        }
    });

    it("THE WORD OF ONE ACCOUNT DOES NOT SERVE ANOTHER, nor one app's another's: a press noted for alice in tokens says nothing of an arrival that names another account or another app, though it carries the note's own value", () => {
        const forAccount = takeReloginNote("tokens", "bob", reloginParams("tokens", "alice-name", true)[RELOGIN_STATE]);
        const forApp = takeReloginNote("exchange", "alice-name", reloginParams("tokens", "alice-name", true)[RELOGIN_STATE]);
        expect([forAccount, forApp]).toEqual([undefined, undefined]);
    });

    it("THE WORD IS EXACTLY `true`: a note that holds anything else in its place is this page's own all the same, and says no press", () => {
        const value = "a".repeat(32);
        for (const word of ["true", "1", 1, {}, [true], null]) {
            window.sessionStorage.setItem(KEY, JSON.stringify({ app: "tokens", account: "alice-name", value, pressed: word }));
            expect(takeReloginNote("tokens", "alice-name", value), JSON.stringify(word)).toEqual({ pressed: false });
        }
    });

    it("WHETHER THE ARRIVAL IS THIS PAGE'S OWN (`takeRelogin`) is said as before, whatever the note says of a press", () => {
        expect(takeRelogin("tokens", "alice-name", reloginParams("tokens", "alice-name", true)[RELOGIN_STATE])).toBe(true);
        expect(takeRelogin("tokens", "bob", reloginParams("tokens", "alice-name", true)[RELOGIN_STATE])).toBe(false);
    });
});

describe("the sign-in page sending itself to get a named account back", () => {
    beforeEach(() => window.sessionStorage.clear());

    it("is nothing where the page left nothing: an address alone names nobody", () => {
        expect(takeTakeover("tokens", "recover", "bob")).toBe(false);
    });

    it("stands once, for the app, the intent and the account it names", () => {
        noteTakeover("tokens", "recover", "bob");
        expect(takeTakeover("tokens", "recover", "bob")).toBe(true);
        expect(takeTakeover("tokens", "recover", "bob")).toBe(false);
        for (const [app, intent, account] of [["btcwallet", "recover", "bob"], ["tokens", "import", "bob"], ["tokens", "recover", "carol"]]) {
            noteTakeover("tokens", "recover", "bob");
            expect(takeTakeover(app, intent, account)).toBe(false);
            // (Gone once looked at, whatever it was looked at for.)
            expect(takeTakeover("tokens", "recover", "bob")).toBe(false);
        }
    });

    it("lasts half a minute, or half an hour where the provider's page comes between", () => {
        vi.useFakeTimers();
        try {
            noteTakeover("tokens", "recover", "bob");
            vi.advanceTimersByTime(31_000);
            expect(takeTakeover("tokens", "recover", "bob")).toBe(false);
            noteTakeover("tokens", "recover", "bob", true);
            vi.advanceTimersByTime(29 * 60 * 1000);
            expect(takeTakeover("tokens", "recover", "bob")).toBe(true);
            noteTakeover("tokens", "recover", "bob", true);
            vi.advanceTimersByTime(31 * 60 * 1000);
            expect(takeTakeover("tokens", "recover", "bob")).toBe(false);
        } finally {
            vi.useRealTimers();
        }
    });
});
