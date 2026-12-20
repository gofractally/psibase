// @vitest-environment node
// THE CHECK's branch BACKGROUND (consent.ts; ../../../BACKGROUND-SEND.md): a transaction no page asked for, that the
// app's own plugin sent of its own accord, is signed only for an app the person switched on, only if it is
// that app's own service's actions and nothing else, and only from a page the dock carries, where the person is told.
import { describe, expect, it } from "vitest";

import { WORDS_MAX } from "./background";
import { type AutoFill, type Claims, type ConsentStores, type Evidence, checkHostTransaction, checkSubmit } from "./consent";
import { KEY_PLAIN, NO_ARGUMENTS, type Transfer, accountNumber, actionsOf, packPublishAppKey, packTransaction, packTransfer } from "./transaction";

const n = (name: string) => accountNumber(name)!;
type Act = { service: string; method: string; data: Uint8Array };
const act = (service: string, method = "act", data: Uint8Array = Uint8Array.of(1, 2, 3)): Act => ({ service, method, data });
const packed = (actions: Act[], user = "alice") => packTransaction(actions.map((a) => ({ sender: user, ...a })));

const refill = (change: Partial<Transfer> = {}): Transfer => ({
    token: 1,
    from: { trustee: n("alice"), beneficiary: n("alice"), kind: 0, tag: 0n },
    to: { trustee: n("vserver"), beneficiary: n("alice"), kind: 31, tag: 0n },
    amount: 801n,
    memo: "Refilling resource buffer",
    data: new Uint8Array(0),
    flags: 0,
    terms: 0,
    ...change,
});
const fuel = (change: Partial<Transfer> = {}): Act[] => [act("tokens", "transfer", packTransfer(refill(change))), act("vserver", "refresh_res", NO_ARGUMENTS)];
const AUTO: AutoFill = { token: 1, capacity: 1000n, thresholdPercent: 20 };

const WORDS = "cancel order 7 at its time";
/** Who has the switch on, as `<user> <app>`. The default: alice, for ex. */
const world = (options: { on?: string[] | "no reader"; entered?: Record<string, string | undefined> } = {}) => {
    const asked: string[] = [];
    const on = options.on ?? ["alice ex"];
    const stores: ConsentStores = {
        enteredAs: async (app) => (options.entered ? options.entered[app] : "alice"),
        autoFill: async () => ({ ok: true, setting: AUTO }),
        ownKeys: async () => ({ firstContact: "03".repeat(65), plain: "02".repeat(33), extended: "02".repeat(65) }),
        ...(on === "no reader" ? {} : { background: async (user: string, app: string) => (asked.push(`${user} ${app}`), on.includes(`${user} ${app}`)) }),
    };
    return { stores, asked };
};
/** A background transaction of ex's plugin as the host hands it on: through a page of ex that the dock carries. */
const claims = (change: Partial<Claims> = {}): Claims => ({ user: "alice", page: "ex", shell: "home", opener: "ex", under: "ex", fuel: 0, confirm: false, background: { words: WORDS }, ...change });
const NOT_TOLD = "no page of ex is open in Home, where the person is told of each transaction sent in the background";
const check = async (actions: Act[], change: Partial<Claims> = {}, options: Parameters<typeof world>[0] = {}) => {
    const result = await checkHostTransaction(packed(actions), claims(change), world(options).stores);
    return result.ok ? result.checked.branch : result.why;
};
const cancel = [act("ex", "cancel")];

describe("BACKGROUND: the app's own transaction, with no page behind it, for an app the person switched on", () => {
    it("is signed when all holds, and answers exactly the actions that may be signed", async () => {
        const { stores, asked } = world();
        const actions = [act("ex", "cancel"), act("ex", "stop")];
        const result = await checkHostTransaction(packed(actions), claims(), stores);
        expect(result.ok && result.checked.branch).toBe("background");
        expect(result.ok && result.checked.actions).toEqual(actionsOf(packed(actions)));
        expect(result.ok && result.checked.evidence).toEqual([]);
        // The switch was read, for who signs and for the app.
        expect(asked).toEqual(["alice ex"]);
    });

    it("REFUSED: THE SWITCH IS OFF (nobody has it on; a place that cannot read it)", async () => {
        const rx = /^"Background transactions" is not switched on for ex as alice on this device$/;
        expect(await check(cancel, {}, { on: [] })).toMatch(rx);
        expect(await check(cancel, {}, { on: "no reader" })).toMatch(rx);
    });

    it("REFUSED: THE SWITCH IS ANOTHER ACCOUNT'S, or another app's", async () => {
        expect(await check(cancel, {}, { on: ["bob ex"] })).toMatch(/not switched on for ex as alice/);
        expect(await check(cancel, {}, { on: ["alice tokens"] })).toMatch(/not switched on for ex as alice/);
        // Bob signs: alice's switch is not his.
        const result = await checkHostTransaction(packed(cancel, "bob"), claims({ user: "bob" }), world({ entered: { home: "bob" } }).stores);
        expect(!result.ok && result.why).toMatch(/not switched on for ex as bob/);
    });

    it("REFUSED: the key store has the dock entered as another account than the one that signs", async () => {
        expect(await check(cancel, {}, { entered: { home: "bob" } })).toMatch(/^not-signed-in: home is not entered as alice/);
    });

    it("REFUSED: ONE ACTION IS ANOTHER SERVICE'S (first, last, the wallet's)", async () => {
        const rx = /^an action of another service is not sent in the background for ex$/;
        expect(await check([act("tokens", "transfer")])).toMatch(rx);
        expect(await check([act("ex"), act("ex"), act("tokens", "transfer")])).toMatch(rx);
        expect(await check([act("chat"), act("ex")])).toMatch(rx);
    });

    it("REFUSED: NO WORDS, words that are too long, words that are not plain", async () => {
        expect(await check(cancel, { background: { words: "" } })).toMatch(/^the words a background transaction is sent under: no words$/);
        expect(await check(cancel, { background: { words: "   " } })).toMatch(/no words/);
        expect(await check(cancel, { background: { words: "x".repeat(WORDS_MAX + 1) } })).toMatch(`more than ${WORDS_MAX} characters`);
        expect(await check(cancel, { background: { words: "cancel\norder" } })).toMatch(/not plain text/);
        expect(await check(cancel, { background: { words: "x".repeat(WORDS_MAX) } })).toBe("background");
    });

    it("REFUSED: a mark that says no words at all", async () => {
        for (const mark of [{}, { words: 7 }, null, "yes"])
            expect(await check(cancel, { background: mark as never })).toMatch(/what a background transaction is sent under is not said/);
    });

    it("REFUSED: AN ACCOUNT-CONTROL SERVICE, whatever its switch says", async () => {
        const all = { on: ["alice accounts", "alice auth-sig", "alice staged-tx", "alice transact", "alice packages"] };
        for (const service of ["accounts", "auth-sig", "staged-tx", "transact", "packages"])
            expect(await check([act(service)], { page: service, under: service, opener: service }, all), service).toMatch(
                new RegExp(`^an action of ${service} is sent from its own page with the person there, never in the background$`),
            );
    });

    it("REFUSED: EVIDENCE, a transaction to be CONFIRMED, a JOINED service", async () => {
        const piece: Evidence = { verifyService: "verify-ex", claim: Uint8Array.of(1), proof: Uint8Array.of(2), by: "ex" };
        expect(await check(cancel, { evidence: [piece] })).toMatch(/^a transaction with evidence is not sent in the background$/);
        expect(await check(cancel, { confirm: true })).toMatch(/^a transaction the person would be asked about is not sent in the background$/);
        expect(await check([act("ex"), act("tokens")], { joined: [{ service: "tokens", how: "standing" }] })).toMatch(/^a transaction several apps' plugins built is not sent in the background$/);
    });

    it("REFUSED: it is not the app's own plugin's (`under` is not the page's app): the mark never falls through to another branch", async () => {
        const rx = /^only ex's own plugin sends ex's transactions in the background$/;
        // What OWN would sign for a page's call, and what STANDING would.
        expect(await check(cancel, { under: undefined })).toMatch(rx);
        expect(await check([act("tokens", "transfer")], { under: "tokens", opener: "tokens" })).toMatch(rx);
    });

    it("WITHOUT THE MARK nothing changed: `under` = the page's app is refused as it was, switch or no switch", async () => {
        expect(await check(cancel, { background: undefined })).toBe("a standing permission is another app's");
    });

    it("REFUSED: a publication at its end (a key is published with what the person is doing)", async () => {
        const publish = act("key-roots", "publishAppKey", packPublishAppKey(n("ex"), KEY_PLAIN, Uint8Array.from({ length: 33 }, () => 2)));
        expect(await check([act("ex", "cancel"), publish])).toMatch(/^a publication rides a transaction the person is making, never one sent in the background$/);
    });

    it("REFUSED: A FUEL PREFIX, in its pinned shape or not: nothing buys fuel in the background. Said before the auto-fill setting or the switch is read", async () => {
        const NEEDS_FUEL = /^it needs fuel: a refill is not bought in the background$/;
        const refilled = [...fuel(), act("ex", "cancel")];
        // The pinned shape, which the same transaction is signed with when a page asked for it (no mark, under nothing).
        expect(await check(refilled, { fuel: 2, under: undefined, background: undefined })).toBe("own");
        const { stores, asked } = world();
        let settingRead = 0;
        const counted: ConsentStores = { ...stores, autoFill: async (user) => (++settingRead, stores.autoFill(user)) };
        const pinned = await checkHostTransaction(packed(refilled), claims({ fuel: 2 }), counted);
        expect(!pinned.ok && pinned.why).toMatch(NEEDS_FUEL);
        // Nothing was read for it: not the person's auto-fill setting, not the switch.
        expect({ settingRead, switchRead: asked }).toEqual({ settingRead: 0, switchRead: [] });
        // Not in the pinned shape: the same words (a background transaction's fuel is not judged, it is refused).
        expect(await check([...fuel({ memo: "pay bob" }), act("ex", "cancel")], { fuel: 2 })).toMatch(NEEDS_FUEL);
        // One leading action marked as fuel: the same.
        expect(await check(refilled, { fuel: 1 })).toMatch(NEEDS_FUEL);
        // Unmarked, the two are another service's actions.
        expect(await check(refilled)).toMatch(/another service is not sent in the background/);
    });

    it("ONLY FROM A PAGE THE DOCK CARRIES, under the dock's session: the person is told there. From the app's page at its own address, never, though the app is entered there and its switch is on; from the terminal page, at its own address or in the dock, never", async () => {
        expect(await check(cancel, { shell: "home" }, { entered: { home: "alice" } })).toBe("background");
        expect(await check(cancel, { shell: "home" }, { entered: { ex: "alice" } })).toMatch(/^not-signed-in: home is not entered as alice/);
        // AT ITS OWN ADDRESS there is no dock above the page to tell the person: refused, and the switch is not read for it.
        const { stores, asked } = world({ entered: { ex: "alice" } });
        const own = await checkHostTransaction(packed(cancel), claims({ shell: undefined }), stores);
        expect(!own.ok && own.why).toBe(NOT_TOLD);
        expect(asked).toEqual([]);
        expect(await check(cancel, { shell: "cli" })).toMatch(/not used from the terminal page/);
        expect(await check(cancel, { shell: "home", terminal: true })).toMatch(/not used from the terminal page/);
    });
});

describe("the mark as each place that hands a transaction on carries it (`checkSubmit`)", () => {
    const tx = { actions: cancel, confirm: false, under: "ex", fuel: 0, opener: "ex" };
    it("with the mark: BACKGROUND; without it the same transaction is refused as before", async () => {
        const { stores } = world();
        expect((await checkSubmit({ ...tx, background: { words: WORDS } }, "ex", "alice", stores, "home")).branch).toBe("background");
        await expect(checkSubmit(tx, "ex", "alice", stores)).rejects.toThrow(/^host: a standing permission is another app's$/);
    });
    it("a refusal of the branch is a `host` failure with its sentence", async () => {
        await expect(checkSubmit({ ...tx, background: { words: WORDS } }, "ex", "alice", world({ on: [] }).stores, "home")).rejects.toThrow(
            /^host: "Background transactions" is not switched on for ex as alice on this device$/,
        );
        // (And where no dock carries the page: the sentence every place says it in.)
        await expect(checkSubmit({ ...tx, background: { words: WORDS } }, "ex", "alice", world().stores)).rejects.toThrow(`host: ${NOT_TOLD}`);
    });
});
