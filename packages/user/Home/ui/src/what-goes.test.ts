import { describe, expect, it } from "vitest";

import { type AskedOf } from "./arrive";
import { type Holds, type Known, blockAsker, blockedToAsk, carrying, whatGoes } from "./what-goes";

// (alice has `forum` in her list. `auth-sig` is her account's own auth service, as the accounts service answered.
// No role is in use. `accounts` is a page of the network's own: in nobody's list, and the store does not list it.
// `evil` is an app she removed: the store lists it, so it is known not to be one of the network's own.)
type Said = boolean | "not-known";
const knows = (over: { list?: string[]; sessionAuth?: Known["sessionAuth"] | "not-kept"; stack?: Known["stack"]; own?: Record<string, Said> } = {}): Known => ({
    inDock: (app) => (over.list ?? ["forum"]).includes(app),
    sessionAuth: over.sessionAuth === "not-kept" ? undefined : (over.sessionAuth ?? { answer: "auth-sig" }),
    stack: over.stack ?? { inUse: false, confirmed: true, auth: [] },
    networksOwn: (app) => {
        const said = over.own?.[app] ?? false;
        return said === "not-known" ? undefined : said;
    },
});
const holds = (over: Partial<Holds> = {}): Holds => ({ storeSaid: true, blocked: [], allowed: [], offer: undefined, refused: undefined, open: [], places: [], loaded: [], front: undefined, onTop: [], ...over });
/** Everything the desk and the settings keep of one app. */
const keeps = (app: string): Partial<Holds> => ({ blocked: [app], allowed: [app], open: [app], places: [app] });
/** The block and the desk's part of what goes. */
const kept = (goes: { blocks: string[]; desk: string[] }) => ({ blocks: goes.blocks, desk: goes.desk });

describe("the chain has not said where an account stands (N): the store has said the list, and `accounts` is in nobody's list", () => {
    // THE FAULT THIS HOLDS (gofractally/psibase#3428, the certain case): the chain's answer is kept for the life of
    // the page, so at the store's first answer of every load it is not there, and a block the person had set on a
    // page of the network's own was dropped there, every time.
    it("its block stays", () => {
        expect(whatGoes(holds(keeps("accounts")), knows({ own: { accounts: "not-known" } })).blocks).toEqual([]);
    });
    it("the place kept in it stays", () => {
        expect(whatGoes(holds(keeps("accounts")), knows({ own: { accounts: "not-known" } })).desk).toEqual([]);
    });
    it("the chain answers that the producers speak for it: both stay", () => {
        expect(kept(whatGoes(holds(keeps("accounts")), knows({ own: { accounts: true } })))).toEqual({ blocks: [], desk: [] });
    });
    it("the chain answers that they do not: both go", () => {
        expect(kept(whatGoes(holds(keeps("accounts")), knows({ own: { accounts: false } })))).toEqual({ blocks: ["accounts"], desk: ["accounts"] });
    });
});

describe("the accounts service has not said which auth service the account in use has (S)", () => {
    it("the block on a page that may be that service's stays", () => {
        expect(whatGoes(holds(keeps("auth-sig")), knows({ sessionAuth: "not-kept" })).blocks).toEqual([]);
    });
    it("the place kept in it stays", () => {
        expect(whatGoes(holds(keeps("auth-sig")), knows({ sessionAuth: "not-kept" })).desk).toEqual([]);
    });
    it("it answers, and it is this account's: both stay", () => {
        expect(kept(whatGoes(holds(keeps("auth-sig")), knows({ sessionAuth: { answer: "auth-sig" } })))).toEqual({ blocks: [], desk: [] });
    });
    it("it answers, and the account's is another: both go", () => {
        expect(kept(whatGoes(holds(keeps("auth-sig")), knows({ sessionAuth: { answer: "auth-other" } })))).toEqual({ blocks: ["auth-sig"], desk: ["auth-sig"] });
    });
    it("it answers that the account has none: that is an answer, and both go", () => {
        expect(kept(whatGoes(holds(keeps("auth-sig")), knows({ sessionAuth: { answer: undefined } })))).toEqual({ blocks: ["auth-sig"], desk: ["auth-sig"] });
    });
});

describe("the stack of roles in use is not confirmed (K): at a start with a kept stack, and whenever it is confirmed again", () => {
    // (alice acts as an account she entered THROUGH a company's account. `auth-multi` is the company's auth service: that of a rung BELOW the one in use, in nobody's list. The account in use has `auth-sig`, as the accounts service answered, so ONLY THE STACK frames `auth-multi`'s page. The stack's services are read as a set.)
    const confirmed = { inUse: true, confirmed: true, auth: ["auth-sig", "auth-multi"] };
    it("the block on a page that may be a service of the stack stays", () => {
        expect(whatGoes(holds(keeps("auth-multi")), knows({ stack: { inUse: true, confirmed: false, auth: [] } })).blocks).toEqual([]);
    });
    it("the place kept in it stays", () => {
        expect(whatGoes(holds(keeps("auth-multi")), knows({ stack: { inUse: true, confirmed: false, auth: [] } })).desk).toEqual([]);
    });
    it("the stack is confirmed, and it is one of its services: both stay", () => {
        expect(kept(whatGoes(holds(keeps("auth-multi")), knows({ stack: confirmed })))).toEqual({ blocks: [], desk: [] });
    });
    it("the stack is confirmed, and it is not: both go", () => {
        expect(kept(whatGoes(holds(keeps("auth-multi")), knows({ stack: { ...confirmed, auth: ["auth-sig", "union-vote"] } })))).toEqual({ blocks: ["auth-multi"], desk: ["auth-multi"] });
    });
    it("NO ROLE IS IN USE: there is no stack to confirm, and nothing waits for one", () => {
        // THE FAULT THIS HOLDS: with no role in use the frame's word is not waited for, so "not confirmed" would be
        // "not known" for good, and nothing would ever go.
        expect(whatGoes(holds(keeps("evil")), knows({ stack: { inUse: false, confirmed: false, auth: [] } })).blocks).toEqual(["evil"]);
    });
});

describe("everything is known", () => {
    const all = { ...keeps("evil"), loaded: ["evil"], front: "evil", onTop: ["evil"], offer: "evil" };
    it("an app that left the list: its block, what it was allowed, the offer to block it, its place, its frame and what is on top for it go", () => {
        expect(whatGoes(holds(all), knows())).toEqual({ blocks: ["evil"], allowed: ["evil"], offer: true, refused: false, desk: ["evil"], frames: ["evil"], front: true, onTop: ["evil"] });
    });
    it("an app that is in the list: nothing goes", () => {
        expect(whatGoes(holds({ ...keeps("forum"), loaded: ["forum"], front: "forum", onTop: ["forum"], offer: "forum" }), knows())).toEqual({ blocks: [], allowed: [], offer: false, refused: false, desk: [], frames: [], front: false, onTop: [] });
    });
    it("each app goes once, whichever record has it: the desk's two, and a frame the desk no longer has", () => {
        expect(whatGoes(holds({ open: ["evil", "forum", "left"], places: ["evil", "gone"], loaded: ["evil", "evil", "stray"], onTop: ["evil", "evil"] }), knows())).toMatchObject({ desk: ["evil", "left", "gone"], frames: ["evil", "stray"], onTop: ["evil"] });
    });
});

describe("the dock's bar: the offer to block, and the line that an approval was not asked for", () => {
    it("the offer stays while it is not known whether the app that asked may be framed", () => {
        expect(whatGoes(holds({ offer: "accounts" }), knows({ own: { accounts: "not-known" } })).offer).toBe(false);
    });
    it("the line stays while that is not known of the app that asked", () => {
        expect(whatGoes(holds({ refused: { app: "wallet", askerApp: "accounts" } }), knows({ own: { accounts: "not-known" } })).refused).toBe(false);
    });
    it("the line goes once the app that asked is known to have left", () => {
        expect(whatGoes(holds({ refused: { app: "wallet", askerApp: "evil" } }), knows()).refused).toBe(true);
    });
    it("the line goes once the app it was refused for may be framed: the person added it, and there is nothing to say", () => {
        expect(whatGoes(holds({ refused: { app: "wallet", askerApp: "forum" } }), knows({ list: ["forum", "wallet"] })).refused).toBe(true);
    });
    it("the line stays while the app it was refused for is not known to be one that may be framed: not known is not yes either", () => {
        expect(whatGoes(holds({ refused: { app: "accounts", askerApp: "forum" } }), knows({ own: { accounts: "not-known" } })).refused).toBe(false);
    });
});

describe("A FRAME IS TAKEN WHERE THE REASON IT WAS MADE BY IS KNOWN TO BE GONE", () => {
    // (No frame is made on "not known", so a loaded frame never owes its place to an answer that is not there. The one
    // thing a loaded frame can wait for is the stack being confirmed AGAIN: it was made by the confirmation before.)
    const loaded = (app: string): Partial<Holds> => ({ open: [app], places: [app], loaded: [app], front: app, onTop: [app] });
    const again = { inUse: true, confirmed: false, auth: ["auth-sig", "auth-multi"] };
    it("an app that left the list loses its frame though the accounts service has not answered: no loaded frame can owe its place to that answer", () => {
        // (The same for a page framed as the network's own that did not come up, main.ts `slotIs`: it is known not to be one.)
        expect(whatGoes(holds(loaded("evil")), knows({ sessionAuth: "not-kept" }))).toMatchObject({ frames: ["evil"], front: true, onTop: ["evil"] });
    });
    it("and the desk keeps its place until that answer: where it was in front it is asked for again, and that waits", () => {
        expect(whatGoes(holds(loaded("evil")), knows({ sessionAuth: "not-kept" })).desk).toEqual([]);
    });
    it("a loaded page of a service of the stack as last confirmed is kept while the stack is confirmed again, with what is on top for it", () => {
        // THE FAULT THIS HOLDS: the store said the list during a reconfirm, and the page of an auth service that ONLY THE
        // STACK frames (a rung's below the one in use, or the person's own) was taken away, with the approval window it had up ended undecided.
        expect(whatGoes(holds(loaded("auth-multi")), knows({ stack: again }))).toMatchObject({ frames: [], front: false, onTop: [] });
    });
    it("it is decided at the confirm: no longer a service of the stack, it goes", () => {
        expect(whatGoes(holds(loaded("auth-multi")), knows({ stack: { inUse: true, confirmed: true, auth: ["auth-sig", "union-vote"] } }))).toMatchObject({ frames: ["auth-multi"], front: true, onTop: ["auth-multi"] });
    });
    it("still one, it stays", () => {
        expect(whatGoes(holds(loaded("auth-multi")), knows({ stack: { ...again, confirmed: true } }))).toMatchObject({ frames: [], front: false, onTop: [] });
    });
    it("a reconfirm keeps no other frame: a page that was no service of the stack as last confirmed goes at once", () => {
        expect(whatGoes(holds(loaded("evil")), knows({ stack: again }))).toMatchObject({ frames: ["evil"], front: true, onTop: ["evil"] });
    });
    it("a stack that was never confirmed keeps no frame: nothing was made by it", () => {
        expect(whatGoes(holds(loaded("auth-multi")), knows({ stack: { inUse: true, confirmed: false, auth: [] } })).frames).toEqual(["auth-multi"]);
    });
});

describe("only this device's copy of the list is there: the store has not answered since the dock started", () => {
    const all = { ...keeps("evil"), offer: "evil", refused: { app: "wallet", askerApp: "evil" }, storeSaid: false };
    it("no block is dropped from the copy", () => {
        expect(whatGoes(holds(all), knows()).blocks).toEqual([]);
    });
    it("nothing of the bar goes by the copy", () => {
        expect(whatGoes(holds(all), knows())).toMatchObject({ offer: false, refused: false });
    });
    it("the desk is held to the copy, as before", () => {
        expect(whatGoes(holds(all), knows()).desk).toEqual(["evil"]);
    });
    it("NOTHING SHE ALLOWED AN APP IS DROPPED WHILE THE LIST IS NOT KNOWN: the copy may be of before she added it", () => {
        // THE FAULT THIS HOLDS: dropped though the list was not known. A load where the store did not answer would
        // take "may reach you when closed" and the camera from an app that is in her list.
        expect(whatGoes(holds(all), knows()).allowed).toEqual([]);
    });
});

describe("WHAT SHE ALLOWED AN APP GOES WHEN THE APP IS NOT IN HER LIST (gofractally/psibase#3494): the list itself says it", () => {
    // (`allowed`: the apps "may reach you when closed" or "may use the camera and microphone" name. Settings shows
    // those two switches only for an app of the list, so off the list an entry can be seen and turned off nowhere.)
    it("an app that left the list: what it was allowed goes", () => {
        expect(whatGoes(holds({ allowed: ["evil", "forum"] }), knows()).allowed).toEqual(["evil"]);
    });
    it("an app that is in the list keeps it", () => {
        expect(whatGoes(holds({ allowed: ["forum", "chat"] }), knows({ list: ["forum", "chat"] })).allowed).toEqual([]);
    });
    it("AN APP OFF THE LIST THAT THE DOCK MAY STILL FRAME (her account's auth service; a page of the network's own): it goes all the same, and the block on it stays", () => {
        // THE FAULT THIS HOLDS: the block's rule taken for these too. Her auth service's page would keep the camera
        // and microphone with no switch anywhere to take them back.
        expect(whatGoes(holds({ allowed: ["auth-sig", "accounts"], blocked: ["auth-sig", "accounts"] }), knows({ own: { accounts: true } }))).toMatchObject({ allowed: ["auth-sig", "accounts"], blocks: [] });
    });
    it("NOTHING WAITS FOR AN ANSWER: not where the chain has not said where the account stands, nor the accounts service which auth service is hers, nor the frame the stack", () => {
        const waits = [knows({ own: { accounts: "not-known" } }), knows({ sessionAuth: "not-kept" }), knows({ stack: { inUse: true, confirmed: false, auth: [] } })];
        expect(waits.map((known) => whatGoes(holds({ allowed: ["accounts", "auth-sig", "auth-multi"] }), known).allowed)).toEqual([["accounts", "auth-sig", "auth-multi"], ["accounts", "auth-sig", "auth-multi"], ["accounts", "auth-sig", "auth-multi"]]);
    });
});

describe("which blocked apps the network is asked about, once the store has said the list (blockedToAsk)", () => {
    it("AN ACCOUNT WITH NO BLOCK OUTSIDE ITS LIST CAUSES NO REQUEST", () => {
        expect(blockedToAsk(["forum", "chat"], knows({ list: ["forum", "chat"] }), () => false)).toEqual([]);
    });
    it("a blocked app outside the list, of which it is not known where its account stands, is asked about", () => {
        expect(blockedToAsk(["forum", "accounts"], knows({ own: { accounts: "not-known" } }), () => false)).toEqual(["accounts"]);
    });
    it("once for an app and a load of the dock", () => {
        expect(blockedToAsk(["accounts"], knows({ own: { accounts: "not-known" } }), (app) => app === "accounts")).toEqual([]);
    });
    it("nothing is asked where that is known, whichever way", () => {
        expect([true, false].map((own) => blockedToAsk(["accounts"], knows({ own: { accounts: own } }), () => false))).toEqual([[], []]);
    });
    it("nothing is asked for what waits only for the accounts service or the stack: those are asked anyway", () => {
        expect(blockedToAsk(["evil", "auth-multi"], knows({ sessionAuth: "not-kept", stack: { inUse: true, confirmed: false, auth: [] } }), () => false)).toEqual([]);
    });
    it("nothing is asked about an app that may be framed for another reason, whatever is not known of its account", () => {
        expect(blockedToAsk(["auth-sig"], knows({ own: { "auth-sig": "not-known" } }), () => false)).toEqual([]);
    });
});

describe("the asking for a block outside the list: the store, then the chain, and what waited is settled (blockAsker)", () => {
    type Standing = { there: boolean; producers: boolean };
    /** A dock that keeps what it is answered, and says what it was asked to do, in order. */
    const dock = (answers: { store?: (app: string) => Promise<{ answer: string | null } | undefined>; chain?: (app: string) => Promise<{ answer: Standing } | undefined>; list?: string[]; account?: (app: string) => boolean; storeSaidNo?: string[] } = {}) => {
        const did: string[] = [];
        const named = new Set<string>();
        const askedOf = new Set<string>(answers.storeSaidNo ?? []);
        const standings = new Map<string, Standing>();
        const said = (): AskedOf => ({
            account: answers.account ?? (() => true),
            storeNamed: (app) => named.has(app),
            storeAsked: (app) => askedOf.has(app),
            storeAsking: () => false,
            offered: () => false,
            standing: (app) => standings.get(app),
        });
        const asker = blockAsker<string | null, Standing>({
            known: () => ({
                inDock: (app) => (answers.list ?? ["forum"]).includes(app),
                sessionAuth: { answer: "auth-sig" },
                stack: { inUse: false, confirmed: true, auth: [] },
                networksOwn: (app) => (named.has(app) ? false : standings.has(app) ? standings.get(app)!.there && standings.get(app)!.producers : undefined),
            }),
            said,
            askStore: (app) => (did.push(`store ${app}`), (answers.store ?? (() => Promise.resolve({ answer: null })))(app)),
            keepStore: (app, answer) => {
                did.push(`keep store ${app}`);
                askedOf.add(app);
                if (answer) named.add(app);
            },
            askChain: (app) => (did.push(`chain ${app}`), (answers.chain ?? (() => Promise.resolve({ answer: { there: true, producers: true } })))(app)),
            keepChain: (app, answer) => {
                did.push(`keep chain ${app}`);
                standings.set(app, answer);
            },
            settle: () => void did.push("settle"),
        });
        return { did, asker };
    };
    it("AN ACCOUNT WITH NO BLOCK OUTSIDE ITS LIST CAUSES NO REQUEST: neither the store nor the chain is asked", async () => {
        const { did, asker } = dock({ list: ["forum", "chat"] });
        await asker.run(["forum", "chat"]);
        expect(did).toEqual([]);
    });
    it("the store is asked first, then the chain; each answer is kept; then what waited is settled, once", async () => {
        const { did, asker } = dock();
        await asker.run(["accounts"]);
        expect(did).toEqual(["store accounts", "keep store accounts", "chain accounts", "keep chain accounts", "settle"]);
    });
    it("the store lists it: that is the answer, and the chain is not asked", async () => {
        const { did, asker } = dock({ store: () => Promise.resolve({ answer: "Evil" }) });
        await asker.run(["evil"]);
        expect(did).toEqual(["store evil", "keep store evil", "settle"]);
    });
    it("ONCE FOR AN APP AND A LOAD: the store's next answer asks nothing again, though nothing was kept", async () => {
        const { did, asker } = dock({ store: () => Promise.resolve(undefined) });
        await asker.run(["accounts"]);
        await asker.run(["accounts"]);
        expect(did).toEqual(["store accounts"]);
    });
    it("nor while the first asking is on its way", async () => {
        const { did, asker } = dock();
        const first = asker.run(["accounts"]);
        await asker.run(["accounts"]);
        await first;
        expect(did.filter((what) => what === "store accounts")).toHaveLength(1);
    });
    it("the store could not be asked: nothing is kept, the chain is not asked, nothing is settled", async () => {
        const { did, asker } = dock({ store: () => Promise.resolve(undefined) });
        await asker.run(["accounts"]);
        expect(did).toEqual(["store accounts"]);
    });
    it("an asking that fails is one that could not be asked", async () => {
        const { did, asker } = dock({ store: () => Promise.reject(new Error("the host is not live")) });
        await asker.run(["accounts"]).catch(() => void did.push("the asking failed whoever ran it"));
        expect(did).toEqual(["store accounts"]);
    });
    it("the chain could not be asked: the store's answer is kept and settled, and no standing is kept", async () => {
        const { did, asker } = dock({ chain: () => Promise.resolve(undefined) });
        await asker.run(["accounts"]);
        expect(did).toEqual(["store accounts", "keep store accounts", "chain accounts", "settle"]);
    });
    it("another account meanwhile (`clear`): an answer that comes late is kept for nobody, and nothing is settled", async () => {
        let answer: (said: { answer: string | null }) => void = () => undefined;
        const { did, asker } = dock({ store: () => new Promise((go) => (answer = go)) });
        const asking = asker.run(["accounts"]);
        asker.clear();
        answer({ answer: null });
        await asking;
        expect(did).toEqual(["store accounts"]);
    });
    it("and after it the app is asked about anew, for the account that is there now", async () => {
        const { did, asker } = dock({ store: () => Promise.resolve(undefined) });
        await asker.run(["accounts"]);
        asker.clear();
        await asker.run(["accounts"]);
        expect(did).toEqual(["store accounts", "store accounts"]);
    });
    it("nothing is asked about a name no account can have", async () => {
        const { did, asker } = dock({ account: () => false });
        await asker.run(["accounts"]);
        expect(did).toEqual([]);
    });
    it("the store had said before that it does not list it (a page asked): the chain alone is asked, and ONCE though it could not be asked", async () => {
        const { did, asker } = dock({ storeSaidNo: ["accounts"], chain: () => Promise.resolve(undefined) });
        await asker.run(["accounts"]);
        expect(did).toEqual(["chain accounts"]);
    });
    it("another account while the CHAIN is asked: the store's answer was kept before; the chain's comes late, is kept for nobody, and nothing is settled for a load that is over", async () => {
        let answer: (said: { answer: Standing }) => void = () => undefined;
        let isAsked: () => void = () => undefined;
        const chainAsked = new Promise<void>((go) => (isAsked = go));
        const { did, asker } = dock({ chain: () => new Promise((go) => ((answer = go), isAsked())) });
        const asking = asker.run(["accounts"]);
        await chainAsked;
        asker.clear();
        answer({ answer: { there: true, producers: true } });
        await asking;
        expect(did).toEqual(["store accounts", "keep store accounts", "chain accounts"]);
    });
});

describe("a frame, and a stack that is NOT IN USE: nothing is kept for a stack that is not there", () => {
    it("whatever was last confirmed, a frame whose reason is gone goes though the accounts service has not answered", () => {
        expect(whatGoes(holds({ loaded: ["auth-multi"] }), knows({ sessionAuth: "not-kept", stack: { inUse: false, confirmed: false, auth: ["auth-multi"] } })).frames).toEqual(["auth-multi"]);
    });
});

describe("what a page asks of the supervisor through the dock: carried, answered, or dropped (`carrying`)", () => {
    // THE FAULT THIS HOLDS (gofractally/psibase#3431): while the stack in use is confirmed again the dock does not speak
    // for a page that only the stack frames, and what that page asked was dropped in silence: its call never ended.
    // (`auth-multi` is the auth service of a rung below the one in use: only the stack frames its page.)
    const again = { inUse: true, confirmed: false, auth: ["auth-sig", "auth-multi"] };
    it("a page the dock speaks for: carried", () => {
        expect(carrying("forum", true, knows())).toBe("carried");
    });
    it("a page it does not speak for now, of a service of the stack AS LAST CONFIRMED, while the stack in use is confirmed again: ANSWERED", () => {
        expect(carrying("auth-multi", false, knows({ stack: again }))).toBe("answered");
    });
    it("a page that is no service of the stack as last confirmed: dropped, as before", () => {
        expect(carrying("evil", false, knows({ stack: again }))).toBe("dropped");
    });
    it("the stack is confirmed, and the dock does not speak for the page: dropped (there is nothing to wait for)", () => {
        expect(carrying("auth-multi", false, knows({ stack: { ...again, confirmed: true } }))).toBe("dropped");
    });
    it("no stack is in use, whatever was last confirmed: dropped", () => {
        expect(carrying("auth-multi", false, knows({ stack: { ...again, inUse: false } }))).toBe("dropped");
    });
    it("GIVING IS NOT ITS TO SAY: it never says `carried` for a page the dock does not speak for, whatever the stack", () => {
        for (const inUse of [true, false]) for (const confirmed of [true, false]) for (const auth of [[], ["auth-multi"]]) expect(carrying("auth-multi", false, knows({ stack: { inUse, confirmed, auth } }))).not.toBe("carried");
    });
    it("and a page the dock speaks for is carried whatever the stack", () => {
        for (const inUse of [true, false]) for (const confirmed of [true, false]) for (const auth of [[], ["auth-multi"]]) expect(carrying("auth-multi", true, knows({ stack: { inUse, confirmed, auth } }))).toBe("carried");
    });
    it("ONE READING OF THE STACK with the frame rule: what such a page asks is answered exactly where its loaded frame is kept, in every state of the stack", () => {
        // (The accounts service has answered another service, and the store lists `auth-multi` in nobody's list: the
        // stack is the one reason left, so the dock speaks for the page only where the stack is confirmed with it.)
        for (const inUse of [true, false])
            for (const confirmed of [true, false])
                for (const auth of [[], ["auth-multi"]]) {
                    const known = knows({ stack: { inUse, confirmed, auth } });
                    const served = inUse && confirmed && auth.includes("auth-multi");
                    const kept = whatGoes(holds({ loaded: ["auth-multi"] }), known).frames.length === 0;
                    expect([inUse, confirmed, auth, carrying("auth-multi", served, known) !== "dropped"]).toEqual([inUse, confirmed, auth, kept]);
                }
    });
});
