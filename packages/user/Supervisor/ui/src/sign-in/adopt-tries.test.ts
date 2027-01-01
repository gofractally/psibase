// @vitest-environment node
// How often the plugins are told of an account before their refusal is believed (adopt-tries.ts; gofractally/psibase#3208).
import { describe, expect, it } from "vitest";

import { APART_MS, TRIES, adopting, bringing, loggingIn, triedAgain } from "./adopt-tries";
import { goesOnWithoutLogin } from "./quiet-entry";

/** What the supervisor says where the vault's frame holds no key to sign with (supervisor.ts). */
const noKey = () => new Error("No key for this account is kept in this browser (PUB_K1_5hLq4aBcDeFg…). Sign in again.");
/** host:login, of an account its query path does not see yet (errors.rs). */
const notFound = () => new Error("Account not found: carol7");
/** host:login, of an account this browser's plugins have not met (errors.rs). */
const notKnown = () => new Error("Account is not known to this device: carol7");
/** host:login, of a key that is not the account's (errors.rs): no wait changes it. */
const wrongKey = () => new Error("Key cannot authorize account: carol7");

/**
 * What tells the plugins, answering from `answers` in turn (a failure is thrown, anything else is the answer), and
 * the waits asked for. After `answers` every further try fails with something never tried again, and is counted: a
 * loop that does not end shows as a count, not as a test that hangs.
 */
const told = (answers: unknown[]) => {
    const waits: number[] = [];
    let tries = 0;
    const adopt = async () => {
        const answer = tries < answers.length ? answers[tries] : new Error("the answers ran out");
        tries += 1;
        if (answer instanceof Error) throw answer;
        return answer;
    };
    const wait = async (ms: number) => {
        waits.push(ms);
    };
    return { adopt, wait, waits, tries: () => tries };
};

/** The failure `run` ends with, or undefined where it does not fail. */
const failureOf = async (run: Promise<unknown>): Promise<unknown> => {
    try {
        await run;
        return undefined;
    } catch (e) {
        return e;
    }
};

describe("which refusals are tried again", () => {
    it("an account the plugins' query path does not see yet is, whoever asks: that path can trail the node by a block", () => {
        expect(triedAgain(notFound(), false)).toBe(true);
        expect(triedAgain(notFound(), true)).toBe(true);
        expect(triedAgain(new Error("Key not found: carol7"), false)).toBe(true);
    });
    it("a failure that is not an Error is read as its text", () => {
        expect(triedAgain("Account not found: carol7", false)).toBe(true);
    });
    it("a failure that names the active key is, as before", () => {
        expect(triedAgain(new Error("the active key of carol7 is not the one given"), false)).toBe(true);
        expect(triedAgain(new Error("the active key of carol7 is not the one given"), true)).toBe(true);
    });
    it("the vault's refusal is where this page has just put a key of the account's in the vault: the query path may still name the key from before it", () => {
        expect(triedAgain(noKey(), true)).toBe(true);
    });
    it("the vault's refusal is NOT where this page put no key anywhere: no wait brings a key into the vault's frame", () => {
        expect(triedAgain(noKey(), false)).toBe(false);
    });
    it("nothing else is: a key that is not the account's, an auth service that is not supported, an account not known here", () => {
        for (const keyPutHere of [true, false]) {
            expect(triedAgain(wrongKey(), keyPutHere)).toBe(false);
            expect(triedAgain(new Error("Account uses unsupported auth service: auth-any"), keyPutHere)).toBe(false);
            expect(triedAgain(notKnown(), keyPutHere)).toBe(false);
        }
    });
});

describe("telling the plugins of an account", () => {
    it("once, with no wait, where they take it", async () => {
        const tell = told(["done"]);
        await adopting(tell.adopt, true, tell.wait);
        expect(tell.tries()).toBe(1);
        expect(tell.waits).toEqual([]);
    });
    it("again after a wait for each refusal that is tried again, until they take it", async () => {
        const tell = told([notFound(), notFound(), "done"]);
        await adopting(tell.adopt, false, tell.wait);
        expect(tell.tries()).toBe(3);
        expect(tell.waits).toEqual([APART_MS, APART_MS]);
    });
    it("so many times at most, with a wait between two tries and none after the last, and fails with the LAST failure", async () => {
        const failures = Array.from({ length: TRIES + 12 }, notFound);
        const tell = told(failures);
        const failure = await failureOf(adopting(tell.adopt, false, tell.wait));
        expect(tell.tries()).toBe(TRIES);
        expect(tell.waits).toEqual(Array.from({ length: TRIES - 1 }, () => APART_MS));
        expect(failure).toBe(failures[TRIES - 1]);
    });
    it("the waits together outlast two blocks of a second each, and are over within six seconds", async () => {
        const tell = told(Array.from({ length: TRIES + 12 }, notFound));
        await failureOf(adopting(tell.adopt, false, tell.wait));
        const whole = tell.waits.reduce((sum, ms) => sum + ms, 0);
        expect(whole).toBeGreaterThanOrEqual(2000);
        expect(whole).toBeLessThan(6000);
    });
    it("ONCE where the vault keeps no key and this page put none there: the refusal is the answer, with no wait", async () => {
        const refusal = noKey();
        const tell = told([refusal, "done"]);
        const failure = await failureOf(adopting(tell.adopt, false, tell.wait));
        expect(failure).toBe(refusal);
        expect(tell.tries()).toBe(1);
        expect(tell.waits).toEqual([]);
    });
    it("again where the vault keeps no key and this page has just put one there", async () => {
        const tell = told([noKey(), noKey(), "done"]);
        await adopting(tell.adopt, true, tell.wait);
        expect(tell.tries()).toBe(3);
        expect(tell.waits).toEqual([APART_MS, APART_MS]);
    });
    it("once for a refusal no wait changes", async () => {
        const refusal = wrongKey();
        const tell = told([refusal, "done"]);
        expect(await failureOf(adopting(tell.adopt, true, tell.wait))).toBe(refusal);
        expect(tell.tries()).toBe(1);
        expect(tell.waits).toEqual([]);
    });
});

describe("logging an account in to an app on this browser", () => {
    /** host:login as the caller hands it over: the login of a known account, and the telling, each answering in turn. */
    const plugins = (answers: { login: unknown[]; adopt?: unknown[] }) => {
        const login = told(answers.login);
        const adopt = told(answers.adopt ?? []);
        return { ways: { login: login.adopt, adopt: adopt.adopt }, wait: adopt.wait, waits: adopt.waits, logins: login.tries, tellings: adopt.tries };
    };

    it("an account the plugins know is logged in, and they are not told of it", async () => {
        const host = plugins({ login: ["logged in"], adopt: ["done"] });
        expect(await loggingIn(host.ways, host.wait)).toBe("logged in");
        expect([host.logins(), host.tellings()]).toEqual([1, 0]);
    });
    it("a login that fails for an account the plugins know fails: they are not told of it", async () => {
        const refusal = noKey();
        const host = plugins({ login: [refusal], adopt: ["done"] });
        expect(await failureOf(loggingIn(host.ways, host.wait))).toBe(refusal);
        expect([host.logins(), host.tellings()]).toEqual([1, 0]);
    });
    it("an account the plugins have not met is told to them, once where they take it", async () => {
        const host = plugins({ login: [notKnown()], adopt: ["done"] });
        expect(await failureOf(loggingIn(host.ways, host.wait))).toBeUndefined();
        expect([host.logins(), host.tellings()]).toEqual([1, 1]);
        expect(host.waits).toEqual([]);
    });
    it("they are told ONCE where the vault's frame holds no key for it, with no wait; the round nobody pressed for goes on from that answer", async () => {
        const refusal = noKey();
        const host = plugins({ login: [notKnown()], adopt: [refusal, "done"] });
        const failure = await failureOf(loggingIn(host.ways, host.wait));
        expect(failure).toBe(refusal);
        expect([host.logins(), host.tellings()]).toEqual([1, 1]);
        expect(host.waits).toEqual([]);
        expect(goesOnWithoutLogin({ quiet: true, entered: true }, true, failure)).toBe(true);
    });
    it("they are told again where their query path does not see the account yet", async () => {
        const host = plugins({ login: [notKnown()], adopt: [notFound(), notFound(), "done"] });
        expect(await failureOf(loggingIn(host.ways, host.wait))).toBeUndefined();
        expect([host.logins(), host.tellings()]).toEqual([1, 3]);
        expect(host.waits).toEqual([APART_MS, APART_MS]);
    });
});

// A KEY THE PERSON BROUGHT AS A KEY FILE (gofractally/psibase#3409). The plugins hand the vault the key and name
// nobody, so a key that reached the vault by them alone was nobody's to it, and stayed when its account was signed out
// of this browser. The vault is handed the key with the account's name FIRST.
describe("signing an account in with a key the person brought as a key file (`bringing`): the vault first, the plugins after", () => {
    /** The three doors, each answering what it is given (a failure is thrown), and what was asked of them, in order. */
    const doors = (answers: { keep?: unknown; adopt?: unknown; drop?: unknown } = {}) => {
        const order: string[] = [];
        const warned: unknown[] = [];
        const door = (name: string, answer: unknown) => async (given?: unknown) => {
            order.push(given === undefined ? name : `${name} ${String(given)}`);
            if (answer instanceof Error) throw answer;
            return answer;
        };
        return {
            order,
            warned,
            asked: {
                keep: door("keep", "keep" in answers ? answers.keep : "k1:02aa") as () => Promise<string>,
                adopt: door("adopt", answers.adopt) as () => Promise<unknown>,
                drop: door("drop", answers.drop) as (publicKey: string) => Promise<void>,
                warn: (failure: unknown) => void warned.push(failure),
            },
        };
    };

    it("THE VAULT IS ASKED BEFORE THE PLUGINS, and where the plugins take the account nothing is taken off again: their answer is the answer", async () => {
        const told = doors({ adopt: "taken" });
        expect(await bringing(told.asked)).toBe("taken");
        expect(told.order).toEqual(["keep", "adopt"]);
    });

    it("THE VAULT DID NOT KEEP THE KEY: the plugins are NOT told, and the vault's own failure is the one that is said", async () => {
        const refusal = new Error("This browser did not keep what the vault has to remember about carol7, so the key was not kept here. It cannot be kept here until this browser does.");
        const told = doors({ keep: refusal, adopt: "taken" });
        expect(await failureOf(bringing(told.asked))).toBe(refusal);
        expect(told.order).toEqual(["keep"]);
    });

    it("THE PLUGINS REFUSE THE ACCOUNT: the vault is asked to take the name off, BY THE NAME IT GAVE THE KEY, and the plugins' failure is the one that is said", async () => {
        const refusal = wrongKey();
        const told = doors({ keep: "r1:03bb", adopt: refusal });
        expect(await failureOf(bringing(told.asked))).toBe(refusal);
        expect(told.order).toEqual(["keep", "adopt", "drop r1:03bb"]);
        expect(told.warned).toEqual([]);
    });

    it("AND WHERE THE TAKING OFF FAILS TOO, the plugins' failure is still the one that is said, and the other is noted", async () => {
        const refusal = wrongKey();
        const silent = new Error("The vault did not answer.");
        const told = doors({ adopt: refusal, drop: silent });
        expect(await failureOf(bringing(told.asked))).toBe(refusal);
        expect(told.order).toEqual(["keep", "adopt", "drop k1:02aa"]);
        expect(told.warned).toEqual([silent]);
    });
});
