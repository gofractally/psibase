// @vitest-environment node
// "NOT ENTERED", IN TYPED FIELDS (consent.ts): the check's three refusals that say an app is not entered as the
// account in this browser carry, beside their sentence, WHICH app's session was asked, WHICH account, and which of
// the three it was. So that nobody reads the two names out of a sentence.
//
//   - `app` is the app WHOSE SESSION WAS ASKED and is not the account's: at the page's own address the page's app,
//     the joined service, the app that keeps the permission; IN THE DOCK the dock's one session for every app.
//   - THE THREE SENTENCES ARE WORD FOR WORD WHAT THEY WERE: pages and tests read them.
//   - every other refusal carries no such field, and a yes carries none;
//   - `checkSubmit` puts the field on the Error it throws as a MARK (./failure.ts `notEnteredOf`).
import { describe, expect, it } from "vitest";

import { type Claims, type ConsentStores, checkHostTransaction, checkSubmit } from "./consent";
import { notEnteredOf } from "./failure";
import { packTransaction } from "./transaction";
import { type ClaimsNamed, byNumber, claimsNamed, named, numberNamed, pageNamed } from "../test/named";

type Act = { service: string; method: string; data: Uint8Array };
const act = (service: string, method = "act"): Act => ({ service, method, data: Uint8Array.of(1, 2, 3) });
const packed = (actions: Act[]) => packTransaction(named(actions.map((a) => ({ sender: "alice", ...a }))));
// (Written by name; handed to the check as it holds them, each account a number: ../test/named.ts.)
const claims = (change: Partial<ClaimsNamed> = {}): Claims => claimsNamed({ user: "alice", page: "shop", opener: "shop", under: undefined, confirm: false, ...change });
/**
 * The key store of a browser: `entered[app]` is who `app` is entered as (none: nobody). A LIST is what the key store
 * answers for that app at each read IN TURN (the last of it from then on): a record that changes between two reads
 * of one check.
 */
const stores = (entered: Record<string, string | undefined | (string | undefined)[]>): ConsentStores => {
    const reads = new Map<string, number>();
    return {
        enteredAs: async (app) => {
            const said = entered[app];
            if (!Array.isArray(said)) return said;
            const turn = reads.get(app) ?? 0;
            reads.set(app, turn + 1);
            return said[Math.min(turn, said.length - 1)];
        },
    };
};
const refused = async (actions: Act[], change: Partial<ClaimsNamed>, entered: Parameters<typeof stores>[0]) => {
    const result = await checkHostTransaction(packed(actions), claims(change), stores(entered));
    if (result.ok) throw new Error(`it was signed (${result.checked.branch})`);
    return result as { ok: false; why: string; notEntered?: unknown };
};

/** A transaction two apps' plugins built: the page's own action, and one the wallet's plugin added and said the user allowed. */
// (`claims`: by name, for the check's claims; `sent`: the same as a transaction that is handed on holds it, by number.)
const JOINED = { actions: [act("shop", "buy"), act("tokens", "transfer")], claims: { joined: [{ service: "tokens", how: "once" }] }, sent: { joined: [{ service: numberNamed("tokens"), how: 1 }] } };
/** A transaction the wallet's plugin built under a standing permission it keeps. */
const STANDING = { actions: [act("tokens", "transfer")], claims: { under: "tokens", opener: "tokens" }, sent: { under: numberNamed("tokens"), opener: "tokens" } };

describe("THE PAGE'S OWN SESSION is not the account's (`why` \"page\")", () => {
    it("AT THE PAGE'S OWN ADDRESS: the page's app and the account, and the sentence as it was", async () => {
        for (const entered of [{ shop: "bob" }, {}]) {
            const no = await refused([act("shop")], {}, entered);
            expect(no.notEntered).toEqual({ app: "shop", account: "alice", why: "page" });
            expect(no.why).toBe("not-signed-in: shop is not entered as alice in this browser");
        }
    });
    it("IN THE DOCK it is the dock's one session that was asked: THAT app is named, not the app the page shows", async () => {
        const dock = await refused([act("shop")], { shell: "home" }, { shop: "alice" });
        expect(dock.notEntered).toEqual({ app: "home", account: "alice", why: "page" });
        expect(dock.why).toBe("not-signed-in: home is not entered as alice in this browser");
    });
});

describe("A JOINED SERVICE's session is not the account's (`why` \"joined\")", () => {
    it("AT THE PAGE'S OWN ADDRESS: the joined service's own session was asked, and it is named; the sentence as it was", async () => {
        for (const tokens of ["bob", undefined]) {
            const no = await refused(JOINED.actions, JOINED.claims, { shop: "alice", tokens });
            expect(no.notEntered).toEqual({ app: "tokens", account: "alice", why: "joined" });
            expect(no.why).toBe("not-signed-in: tokens, whose plugin allowed its action, is not entered as alice in this browser");
        }
    });
    it("IN THE DOCK the dock's one session is asked for the joined service too, so this refusal comes only where THE KEY STORE ANSWERS DIFFERENTLY AT ITS SECOND READ in one check: the dock is named (its session was asked), and the sentence names the joined service as it did", async () => {
        // (The first read is the page's own session, which in the dock is the same record: it said alice, or the check had refused there.)
        const no = await refused(JOINED.actions, { ...JOINED.claims, shell: "home" }, { home: ["alice", undefined], shop: "alice", tokens: "alice" });
        expect(no.notEntered).toEqual({ app: "home", account: "alice", why: "joined" });
        expect(no.why).toBe("not-signed-in: tokens, whose plugin allowed its action, is not entered as alice in this browser");
    });
});

describe("THE APP THAT KEEPS A STANDING PERMISSION is not entered as the account (`why` \"standing\")", () => {
    it("AT THE PAGE'S OWN ADDRESS: that app's own session was asked, and it is named; the sentence as it was", async () => {
        for (const tokens of ["bob", undefined]) {
            const no = await refused(STANDING.actions, STANDING.claims, { shop: "alice", tokens });
            expect(no.notEntered).toEqual({ app: "tokens", account: "alice", why: "standing" });
            expect(no.why).toBe("not-signed-in: tokens, which keeps the permission, is not entered as alice in this browser");
        }
    });
    it("IN THE DOCK, as for a joined service: only where THE KEY STORE ANSWERS DIFFERENTLY AT ITS SECOND READ; the dock is named, and the sentence names the keeper as it did", async () => {
        const no = await refused(STANDING.actions, { ...STANDING.claims, shell: "home" }, { home: ["alice", "bob"], shop: "alice", tokens: "alice" });
        expect(no.notEntered).toEqual({ app: "home", account: "alice", why: "standing" });
        expect(no.why).toBe("not-signed-in: tokens, which keeps the permission, is not entered as alice in this browser");
    });
});

describe("NO OTHER ANSWER OF THE CHECK carries the field", () => {
    it("a refusal for another reason has none: nobody signed in, another service's action, a question nobody asks, a page that is no app's, a plugin that names itself, a way of allowing this host does not know", async () => {
        const everywhere = { shop: "alice", tokens: "alice", home: "alice" };
        const others: [Act[], Partial<ClaimsNamed>][] = [
            [[act("shop")], { user: "" }],
            [[act("tokens")], {}],
            [[act("shop")], { confirm: true }],
            [[act("shop")], { page: "Shop" }],
            [[act("shop")], { under: "shop" }],
            [JOINED.actions, { joined: [{ service: "tokens", how: "always" }] }],
        ];
        for (const [actions, change] of others) {
            const no = await refused(actions, change, everywhere);
            // (Said beside a failure here: the refusal's own sentence, which is none of the three.)
            expect("notEntered" in no, no.why).toBe(false);
        }
    });
});

describe("`checkSubmit` THROWS THE REFUSAL WITH THE FIELD ON IT AS A MARK", () => {
    const request = (actions: Act[], more: object = {}) => ({ actions: actions.map(byNumber), confirm: false, under: undefined, opener: "shop", ...more });
    const thrown = (work: Promise<unknown>) =>
        work.then(
            () => {
                throw new Error("it was signed");
            },
            (e: Error) => e,
        );
    it("each of the three, and the page's own in the dock: the mark is the check's field, and the Error's text is the sentence as it was", async () => {
        const shop = pageNamed("shop");
        const page = await thrown(checkSubmit(request([act("shop")]), shop, "alice", stores({})));
        const joined = await thrown(checkSubmit(request(JOINED.actions, JOINED.sent), shop, "alice", stores({ shop: "alice" })));
        const standing = await thrown(checkSubmit(request(STANDING.actions, STANDING.sent), shop, "alice", stores({ shop: "alice", tokens: "bob" })));
        // (In the dock: the page's app is handed in, and the dock is said beside it, as the frame says it.)
        const dock = await thrown(checkSubmit(request([act("shop")]), shop, "alice", stores({ shop: "alice" }), "home"));
        expect([page, joined, standing, dock].map((e) => [e.message, notEnteredOf(e)])).toEqual([
            ["not-signed-in: shop is not entered as alice in this browser", { app: "shop", account: "alice", why: "page" }],
            ["not-signed-in: tokens, whose plugin allowed its action, is not entered as alice in this browser", { app: "tokens", account: "alice", why: "joined" }],
            ["not-signed-in: tokens, which keeps the permission, is not entered as alice in this browser", { app: "tokens", account: "alice", why: "standing" }],
            ["not-signed-in: home is not entered as alice in this browser", { app: "home", account: "alice", why: "page" }],
        ]);
    });
    it("a refusal for another reason is thrown with no mark", async () => {
        const other = await thrown(checkSubmit(request([act("tokens")]), pageNamed("shop"), "alice", stores({ shop: "alice" })));
        expect("notEntered" in other, other.message).toBe(false);
    });
});
