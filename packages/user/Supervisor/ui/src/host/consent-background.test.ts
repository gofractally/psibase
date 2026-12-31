// @vitest-environment node
// THE CHECK's branch BACKGROUND (consent.ts; ../../../BACKGROUND-SEND.md): a transaction no page asked for, that the
// app's own plugin sent of its own accord, is signed only for an app the person switched on, only if it is
// that app's own service's actions and nothing else, and only from a page the dock carries, where the person is told.
import { describe, expect, it } from "vitest";

import { accountName } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { WORDS_MAX } from "./background";
import { type Claims, type ConsentStores, type Evidence, checkHostTransaction, checkSubmit } from "./consent";
import { KEY_PLAIN, accountNumber, actionsOf, packPublishAppKey, packTransaction } from "./transaction";
import { type ClaimsNamed, byNumber, claimsNamed, named, pageNamed } from "../test/named";

const n = (name: string) => accountNumber(name)!;
type Act = { service: string; method: string; data: Uint8Array };
const act = (service: string, method = "act", data: Uint8Array = Uint8Array.of(1, 2, 3)): Act => ({ service, method, data });
const packed = (actions: Act[], user = "alice") => packTransaction(named(actions.map((a) => ({ sender: user, ...a }))));

const WORDS = "cancel order 7 at its time";
/** Who has the switch on, as `<user> <app>`. The default: alice, for ex. */
const world = (options: { on?: string[] | "no reader"; entered?: Record<string, string | undefined> } = {}) => {
    const asked: string[] = [];
    const on = options.on ?? ["alice ex"];
    const stores: ConsentStores = {
        enteredAs: async (app) => (options.entered ? options.entered[app] : "alice"),
        ownKeys: async () => ({ firstContact: new Uint8Array(65).fill(3), plain: new Uint8Array(33).fill(2), extended: new Uint8Array(65).fill(2) }),
        ...(on === "no reader" ? {} : { background: async (user: string, app: string) => (asked.push(`${user} ${app}`), on.includes(`${user} ${app}`)) }),
    };
    return { stores, asked };
};
/** A background transaction of ex's plugin as the host hands it on: through a page of ex that the dock carries. */
// (Written by name; handed to the check as it holds them, each account a number: ../test/named.ts.)
const claims = (change: Partial<ClaimsNamed> = {}): Claims =>
    claimsNamed({ user: "alice", page: "ex", shell: "home", opener: "ex", under: "ex", confirm: false, background: { words: WORDS }, ...change });
const NOT_TOLD = "no page of ex is open in Home, where the person is told of each transaction sent in the background";
const check = async (actions: Act[], change: Partial<ClaimsNamed> = {}, options: Parameters<typeof world>[0] = {}) => {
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
        const piece: Evidence = { verifyService: n("verify-ex"), claim: Uint8Array.of(1), proof: Uint8Array.of(2), by: n("ex") };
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

    describe("AN APP WHOSE NAME IS NUMBERED BY A HASH keeps its own background sends: `under` is the page's own app BY NUMBER, and no name is asked of that number", () => {
        /** A name of 23 letters and hyphens: the code does not fit, so its number is a hash of it and spells no name. */
        const LONG = "an-app-with-a-long-name";
        const mine = { page: LONG, opener: LONG, under: LONG };
        const on = { on: [`alice ${LONG}`] };
        it("its own plugin's send, with its switch on, through its page in the dock: SIGNED, and the switch is read by its name", async () => {
            expect(accountName(n(LONG))).toMatch(/^#/);
            // THE FAULT: whether `under` is an app is asked of the number first (`isApp`), which spells no name: refused
            // as what keeps a standing permission, before it is compared with the page's.
            expect(await check([act(LONG, "tidy")], mine, on)).toBe("background");
            // (Its switch off: refused as any app's, in its own name.)
            expect(await check([act(LONG, "tidy")], mine, { on: [] })).toBe(`"Background transactions" is not switched on for ${LONG} as alice on this device`);
        });
        it("REFUSED: a hashed `under` that is NOT the page's, on another app's page and on another hashed app's", async () => {
            const OTHER = "another-long-name-12345";
            expect(accountName(n(OTHER))).toMatch(/^#/);
            // THE FAULT: any `under` whose number spells no name is taken for the page's own app.
            expect(await check(cancel, { under: LONG }, { on: ["alice ex", `alice ${LONG}`] })).toBe("only ex's own plugin sends ex's transactions in the background");
            expect(await check([act(LONG, "tidy")], { ...mine, under: OTHER }, on)).toBe(`only ${LONG}'s own plugin sends ${LONG}'s transactions in the background`);
        });
        it("REFUSED: an account-control service whose name is numbered by a hash, by the page's own NAME", async () => {
            const GUARDED = "auth-with-a-long-name-1";
            expect(accountName(n(GUARDED))).toMatch(/^#/);
            // THE FAULT: what is asked of the page is asked of its number's list alone, and the name's beginning is not read.
            expect(await check([act(GUARDED, "setKey")], { page: GUARDED, opener: GUARDED, under: GUARDED }, { on: [`alice ${GUARDED}`] })).toBe(
                `an action of ${GUARDED} is sent from its own page with the person there, never in the background`,
            );
        });
    });

    it("REFUSED: a publication at its end (a key is published with what the person is doing)", async () => {
        const publish = act("key-roots", "publishAppKey", packPublishAppKey(n("ex"), KEY_PLAIN, Uint8Array.from({ length: 33 }, () => 2)));
        expect(await check([act("ex", "cancel"), publish])).toMatch(/^a publication rides a transaction the person is making, never one sent in the background$/);
    });

    it("ONLY FROM A PAGE THE DOCK CARRIES, under the dock's session: the person is told there. From the app's page at its own address, never, though the app is entered there and its switch is on", async () => {
        expect(await check(cancel, { shell: "home" }, { entered: { home: "alice" } })).toBe("background");
        expect(await check(cancel, { shell: "home" }, { entered: { ex: "alice" } })).toMatch(/^not-signed-in: home is not entered as alice/);
        // AT ITS OWN ADDRESS there is no dock above the page to tell the person: refused, and the switch is not read for it.
        const { stores, asked } = world({ entered: { ex: "alice" } });
        const own = await checkHostTransaction(packed(cancel), claims({ shell: undefined }), stores);
        expect(!own.ok && own.why).toBe(NOT_TOLD);
        expect(asked).toEqual([]);
    });
});

describe("the mark as each place that hands a transaction on carries it (`checkSubmit`)", () => {
    const tx = { actions: cancel.map(byNumber), confirm: false, under: n("ex"), opener: "ex" };
    const ex = pageNamed("ex");
    it("with the mark: BACKGROUND; without it the same transaction is refused as before", async () => {
        const { stores } = world();
        expect((await checkSubmit({ ...tx, background: { words: WORDS } }, ex, "alice", stores, "home")).branch).toBe("background");
        await expect(checkSubmit(tx, ex, "alice", stores)).rejects.toThrow(/^host: a standing permission is another app's$/);
    });
    it("a refusal of the branch is a `host` failure with its sentence", async () => {
        await expect(checkSubmit({ ...tx, background: { words: WORDS } }, ex, "alice", world({ on: [] }).stores, "home")).rejects.toThrow(
            /^host: "Background transactions" is not switched on for ex as alice on this device$/,
        );
        // (And where no dock carries the page: the sentence every place says it in.)
        await expect(checkSubmit({ ...tx, background: { words: WORDS } }, ex, "alice", world().stores)).rejects.toThrow(`host: ${NOT_TOLD}`);
    });
});
