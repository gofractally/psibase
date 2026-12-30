// BEFORE THE VAULT'S WINDOW MAKES A PASSKEY it asks the invite's page where the sign-up stands (accept.ts,
// "standing"), and goes on only for `not-confirmed`. The page answers from three readings: the invite's state, the
// name, and THE EARLY CHECK of its own host's list of the code that checks a key (gofractally/psibase#3275): a network
// that cannot check the invite's key must not cost the person a passkey. A check only: its answer carries no hash, and
// the creating transaction reads the list again when it is signed (create.test.ts).
import { afterEach, describe, expect, it, vi } from "vitest";

import { accountNumber } from "../../../../shared-ui/lib/account-codec.ts";
import { INVITE_KEY_CHECKER, askCheckers, earlyCheck, standingNow, standingOf } from "./create";
import { HOST_CHECKERS, packCheckers } from "./new-form.testkit";

afterEach(() => vi.unstubAllGlobals());

/** A host that answers `body` with `status` and the content type; `times`: how often it was asked. */
const host = (body: Uint8Array, status = 200, type = "application/octet-stream") => {
    const asked = { times: 0 };
    vi.stubGlobal("fetch", async () => (asked.times++, new Response(body as BodyInit, { status, headers: { "Content-Type": type } })));
    return asked;
};
const without = (name: string) => HOST_CHECKERS.filter((checker) => checker.account !== accountNumber(name));

describe("the early check of this host's list (`earlyCheck`)", () => {
    it("a list with the entry of the invite key's checker account: nothing stands in the way; the list is asked once", async () => {
        const asked = host(packCheckers(HOST_CHECKERS));
        expect([await earlyCheck(askCheckers, INVITE_KEY_CHECKER), asked.times]).toEqual([undefined, 1]);
    });
    it("THE ACCOUNT IS THE ONE ASKED FOR: a list without its entry is `network-cannot` with the library's words, whatever else the list has; one that lacks only another's is not", async () => {
        host(packCheckers(without(INVITE_KEY_CHECKER)));
        expect(await earlyCheck(askCheckers, INVITE_KEY_CHECKER)).toEqual({ created: false, code: "network-cannot", detail: "this chain cannot check that type of key" });
        host(packCheckers(without("verify-k1")));
        expect(await earlyCheck(askCheckers, INVITE_KEY_CHECKER)).toBeUndefined();
    });
    it("a host with no such list (404) is `network-cannot`: pressing again does not mend it", async () => {
        host(new TextEncoder().encode("Not Found"), 404, "text/plain");
        expect(await earlyCheck(askCheckers, INVITE_KEY_CHECKER)).toEqual({ created: false, code: "network-cannot", detail: "this network does not say which code checks a key" });
    });
    it("a list that was not answered as it should be is `no-answer`, with what happened for whoever is asked to help: another status, no answer at all", async () => {
        host(packCheckers(HOST_CHECKERS), 503);
        expect(await earlyCheck(askCheckers, INVITE_KEY_CHECKER)).toEqual({ created: false, code: "no-answer", detail: "the network did not say which code checks a key (503)" });
        vi.stubGlobal("fetch", async () => {
            throw new TypeError("Failed to fetch");
        });
        expect(await earlyCheck(askCheckers, INVITE_KEY_CHECKER)).toEqual({ created: false, code: "no-answer", detail: "Failed to fetch" });
    });
});

describe("the three readings together (`standingNow`): NO PASSKEY IS MADE WHERE NOTHING COULD BE READ", () => {
    const good = { state: async () => "open", checkers: async () => HOST_CHECKERS, name: async () => ({ ok: true, taken: false }) };
    const down = async (): Promise<never> => {
        throw new Error("the network answered 503");
    };
    it("all three read, and good: the window may go on", async () => {
        expect(await standingNow(good, INVITE_KEY_CHECKER)).toEqual({ created: false, code: "not-confirmed" });
    });
    it("what they read is what is answered: an invite that ran out, a list with no entry, a name that is taken", async () => {
        expect([
            await standingNow({ ...good, state: async () => "expired" }, INVITE_KEY_CHECKER),
            await standingNow({ ...good, checkers: async () => without(INVITE_KEY_CHECKER) }, INVITE_KEY_CHECKER),
            await standingNow({ ...good, name: async () => ({ ok: false, taken: true }) }, INVITE_KEY_CHECKER),
        ]).toEqual([{ created: false, code: "ticket-expired" }, { created: false, code: "network-cannot", detail: "this chain cannot check that type of key" }, { created: false, code: "name-taken" }]);
    });
    it("the invite's state cannot be read: `no-answer` (never `not-confirmed`, on which a passkey is made), with what happened for whoever is asked to help", async () => {
        expect(await standingNow({ ...good, state: down }, INVITE_KEY_CHECKER)).toEqual({ created: false, code: "no-answer", detail: "the network answered 503" });
    });
    it("the name cannot be read: `no-answer`", async () => {
        expect(await standingNow({ ...good, name: down }, INVITE_KEY_CHECKER)).toEqual({ created: false, code: "no-answer", detail: "the network answered 503" });
    });
    it("the list cannot be read: `no-answer`", async () => {
        expect(await standingNow({ ...good, checkers: down }, INVITE_KEY_CHECKER)).toEqual({ created: false, code: "no-answer", detail: "the network answered 503" });
    });
});

describe("where the sign-up stands, as the vault's window is told before it makes a passkey (`standingOf`)", () => {
    const FREE = { ok: true, taken: false };
    const TAKEN = { ok: false, taken: true };
    const CANNOT = { created: false as const, code: "network-cannot", detail: "this chain cannot check that type of key" };
    const UNANSWERED = { created: false as const, code: "no-answer", detail: "Failed to fetch" };

    it("an open invite, a list that can check the key, a free name: the window may go on (`not-confirmed`), and only then", () => {
        expect(standingOf("open", undefined, FREE)).toEqual({ created: false, code: "not-confirmed" });
    });
    it("an invite that is not open is said first, whatever the list and the name are", () => {
        expect([standingOf("expired", CANNOT, TAKEN), standingOf("used", undefined, FREE)]).toEqual([
            { created: false, code: "ticket-expired" },
            { created: false, code: "ticket-unknown" },
        ]);
    });
    it("A LIST THAT COULD NOT BE HAD STOPS IT, free name or not: no passkey is made for a key this network cannot check, and it is said before the name (another name does not mend it)", () => {
        expect([standingOf("open", CANNOT, FREE), standingOf("open", CANNOT, TAKEN), standingOf("open", UNANSWERED, FREE)]).toEqual([CANNOT, CANNOT, UNANSWERED]);
    });
    it("a name that is taken, and one that is no account's name", () => {
        expect([standingOf("open", undefined, TAKEN), standingOf("open", undefined, { ok: false, taken: false })]).toEqual([
            { created: false, code: "name-taken" },
            { created: false, code: "name-invalid" },
        ]);
    });
});
