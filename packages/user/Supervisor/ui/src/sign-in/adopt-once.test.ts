// AN ADOPT IS ASKED ONCE, AND ITS REFUSAL IS THE CALLER'S AS IT CAME (gofractally/psibase#3146).
//
// device.ts `adoptFor`, `adoptFromVault` and `loginFor` tell the plugins an account is to be used here. They asked up
// to eight times, 700 ms apart, whenever the refusal's words held "not found", "active key" or "no key". The vault's
// own refusal for an account it keeps no key of in this browser holds "no key", and only the account's passkey
// changes it: a person whose browser keeps the vault's frame apart waited five seconds before being asked for it.
//
// Held here, with the plugins' answers played: whatever the plugins refuse with, each of the three asks ONCE, asks
// for NO TIMER, and hands the caller THE REFUSAL ITSELF. What is refused is as the page is given it (common-lib
// supervisor.ts `onFunctionCallResponse`): a plugin's error as a `PluginError` with the plugin's words, the
// supervisor's own as a `GenericError`.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { GenericError, PluginError } from "@psibase/common-lib";

import { adoptFor, adoptFromVault, loginFor } from "./device";
import type { Unlocked } from "./passkey";

type Asked = { service: string; plugin: string; intf: string; method: string; params: unknown[] };

const played = vi.hoisted(() => ({
    /** Every call into a plugin, in order. */
    asked: [] as Asked[],
    /** What a plugin's function answers: returns, or throws its refusal. None: it answers nothing, well. */
    answers: {} as Record<string, (call: Asked) => unknown>,
    /** The vault's `pk/adopt` (passkey.ts `adoptInVault`). */
    vault: vi.fn(),
}));
vi.mock("@psibase/common-lib", async (actual) => ({
    ...(await actual<typeof import("@psibase/common-lib")>()),
    getSupervisor: () => ({
        functionCall: async (call: Asked) => {
            played.asked.push(call);
            return played.answers[call.method]?.(call);
        },
    }),
}));
vi.mock("./passkey", async (actual) => ({ ...(await actual<typeof import("./passkey")>()), adoptInVault: played.vault }));

const LOGIN = { service: "host", plugin: "login" };
/**
 * The refusals, each in the words of its source:
 *   - the vault keeps no key for the key the account has: Supervisor/ui/src/supervisor.ts `sign`, the code `no-key`;
 *   - the account is not on the chain as the plugins read it: Host/plugin/login/src/errors.rs `AccountNotFound`
 *     (Transact/plugin/query-auth/src/errors.rs has the same words);
 *   - any other: here the node's refusal of the login itself, as Transact/plugin/query-auth/src/lib.rs hands on an
 *     answer that is not JSON.
 */
const refusals = {
    "the vault keeps no key of the account in this browser": () => new GenericError("No key for this account is kept in this browser (k1:02b313f39df4d…). Sign in again."),
    "the plugins find no such account": () => new PluginError(LOGIN, "Account not found: alice"),
    "any other refusal": () => new PluginError({ service: "transact", plugin: "query-auth" }, "Bad response: Invalid body type"),
};
const UNKNOWN_HERE = () => new PluginError(LOGIN, "Account is not known to this device: alice");

const unlocked = { handle: "h" } as Unlocked;
const KEYS = { owner: { key: "", seq: "3" }, active: { key: "", seq: "5" } };

/** What the caller is given: the value, or what was thrown, as it was thrown. */
const outcome = (call: Promise<unknown>) =>
    call.then(
        (value) => ({ value }),
        (refusal: unknown) => ({ refusal }),
    );

describe("an adopt is asked once, and its refusal is the caller's as it came", () => {
    /** Every timer asked for. */
    const timers = () => vi.mocked(globalThis.setTimeout);
    beforeEach(() => {
        played.asked.length = 0;
        played.answers = {};
        played.vault.mockReset().mockResolvedValue({});
        // (A timer that is asked for runs at once here, so that a call that waits and asks again is seen to its end.)
        vi.useFakeTimers();
        vi.spyOn(globalThis, "setTimeout");
    });
    afterEach(() => {
        vi.restoreAllMocks();
        vi.useRealTimers();
    });
    /** The call to its end, whatever timers it asks for on the way. */
    const ended = async (call: Promise<unknown>) => {
        const result = outcome(call);
        await vi.runAllTimersAsync();
        return result;
    };
    const methods = () => played.asked.map((call) => call.method);

    for (const [said, make] of Object.entries(refusals)) {
        describe(said, () => {
            it("a key file's account (`adoptFor`): asked once, no timer, the refusal itself", async () => {
                const refusal = make();
                played.answers.adoptAccountFor = () => {
                    throw refusal;
                };
                const result = await ended(adoptFor("tokens", "alice", "PEM"));
                expect(methods()).toEqual(["adoptAccountFor"]);
                expect(timers()).not.toHaveBeenCalled();
                expect((result as { refusal: unknown }).refusal).toBe(refusal);
            });

            it("a passkey's account (`adoptFromVault`): the vault takes the key, then asked once, no timer, the refusal itself", async () => {
                const refusal = make();
                played.answers.adoptVaultAccountFor = () => {
                    throw refusal;
                };
                const result = await ended(adoptFromVault("tokens", unlocked, "alice", KEYS));
                expect(played.vault.mock.calls).toEqual([[unlocked, "alice", "3", "5"]]);
                expect(methods()).toEqual(["adoptVaultAccountFor"]);
                expect(timers()).not.toHaveBeenCalled();
                expect((result as { refusal: unknown }).refusal).toBe(refusal);
            });

            it("an account the plugins here have not met (`loginFor`): they are told once, no timer, the refusal itself", async () => {
                const refusal = make();
                played.answers.loginFor = () => {
                    throw UNKNOWN_HERE();
                };
                played.answers.adoptVaultAccountFor = () => {
                    throw refusal;
                };
                const result = await ended(loginFor("tokens", "alice"));
                expect(methods()).toEqual(["loginFor", "adoptVaultAccountFor"]);
                expect(timers()).not.toHaveBeenCalled();
                expect((result as { refusal: unknown }).refusal).toBe(refusal);
            });
        });
    }

    it("what the plugins are asked: the app, the account, and for a key file the key", async () => {
        await ended(adoptFor("tokens", "alice", "PEM"));
        await ended(adoptFromVault("tokens", unlocked, "alice", KEYS));
        played.answers.loginFor = () => {
            throw UNKNOWN_HERE();
        };
        await ended(loginFor("tokens", "alice"));
        expect(played.asked).toEqual([
            { service: "host", plugin: "login", intf: "admin", method: "adoptAccountFor", params: ["tokens", "alice", "PEM"] },
            { service: "host", plugin: "login", intf: "admin", method: "adoptVaultAccountFor", params: ["tokens", "alice"] },
            { service: "host", plugin: "login", intf: "admin", method: "loginFor", params: ["tokens", "alice"] },
            { service: "host", plugin: "login", intf: "admin", method: "adoptVaultAccountFor", params: ["tokens", "alice"] },
        ]);
    });

    it("`loginFor` refused for anything but an account the plugins have not met: they are not told of it, and the refusal is the caller's", async () => {
        for (const make of Object.values(refusals)) {
            played.asked.length = 0;
            const refusal = make();
            played.answers.loginFor = () => {
                throw refusal;
            };
            const result = await ended(loginFor("tokens", "alice"));
            expect(methods()).toEqual(["loginFor"]);
            expect((result as { refusal: unknown }).refusal).toBe(refusal);
        }
        expect(timers()).not.toHaveBeenCalled();
    });

    it("the vault does not take the key: the plugins are not asked", async () => {
        const refused = new Error("the passkey's handle is gone");
        played.vault.mockRejectedValue(refused);
        const result = await ended(adoptFromVault("tokens", unlocked, "alice", KEYS));
        expect(methods()).toEqual([]);
        expect((result as { refusal: unknown }).refusal).toBe(refused);
    });
});
