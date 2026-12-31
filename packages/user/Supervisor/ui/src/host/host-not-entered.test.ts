// @vitest-environment node
// "NOT ENTERED", TOLD TO THE PAGE IN TYPED FIELDS, in the host (host.ts).
//
// The check before a client plugin's transaction is signed refuses where an app is not entered as the account in this
// browser (./consent.ts: the page's own session, a joined service's, the keeper of a standing permission). Its failure
// says which app and which account by a MARK (./failure.ts `markNotEntered`), never by its text. What the host does
// with it:
//
//   - THE PAGE whose call it was is answered by the host itself when that call ENDS IN AN ERROR, whatever the plugin
//     made of the refusal: the code `not-entered`, one sentence that states the fact, and the fields. No remedy is in
//     the sentence: the page knows where it is and writes its own.
//   - A PLUGIN THAT ANSWERS ITS PAGE AS DONE is not overruled.
//   - THE NOTE GOES WITH THE ANSWER: the page's next call is not answered with it. It goes with the page and with the
//     plugin too.
//   - NOTHING FOR A LIVE QUERY, NOTHING IN THE BACKGROUND, NOTHING TOLD TO THE DOCK, and no hop offered.
//   - WHERE THIS DEVICE ALSO COULD NOT SIGN in the same call (`key-needed`), that is answered as it always was.
//
// No broker runs here: the host is handed the broker's host calls and outcomes as records (the stand-in of
// host-key-needed.test.ts).
import { describe, expect, it } from "vitest";

import { memoryBackground } from "./background-store";
import type { HostCall, Outcome } from "./broker";
import { type NotEntered, asNotEntered, markKeyNeeded, markNotEntered, notEnteredOf } from "./failure";
import { type Channel, ClientHost, type HostDeps, type Payload, type SubmitRequest, type Submitted, notEnteredWords } from "./host";
import { appliedOf, handedOut } from "../test/handed-out";
import { channelOf } from "../test/named";

const CHAIN = "c0ffee";
/** The check's three sentences (./consent.ts), for the account `alice`: what the plugin is told. */
const PAGE = "not-signed-in: tokens is not entered as alice in this browser";
const JOINED = "not-signed-in: tokens, whose plugin allowed its action, is not entered as alice in this browser";
const STANDING = "not-signed-in: tokens, which keeps the permission, is not entered as alice in this browser";
/** The vault's refusal (../supervisor.ts), which has a mark of its own. */
const LOCKED = "needs-user: alice's vault is locked. Use your passkey to unlock it, then try again.";

type Answer = { method: string; value: unknown };

/** The check refused: the failure of the signing step, with its mark. */
const refused = (text: string, mark: NotEntered) => async (): Promise<Submitted> => {
    throw markNotEntered(new Error(text), mark);
};

const made = (options: { enteredAs?: (app: string) => Promise<string | undefined> } = {}) => {
    const store = memoryBackground();
    /** Every transaction handed on to be signed, in turn. */
    const submitted: SubmitRequest[] = [];
    /** What becomes of each, in turn. None said: applied in block 12. */
    const fates: ((request: SubmitRequest) => Promise<Submitted>)[] = [];
    const answers = new Map<number, Answer>();
    const waiting = new Map<number, (answer: Answer) => void>();
    const host = new ClientHost({
        user: "alice",
        chain: CHAIN,
        session: 3,
        submit: async (request: SubmitRequest) => (submitted.push(request), (fates.shift() ?? (async () => ({ block: 12 })))(request)),
        query: async () => {
            throw new Error("the node is asked nothing here");
        },
        headStamp: async () => 12,
        now: () => 1_800_000_000_000,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
        backgroundStore: store,
        ...(options.enteredAs ? { enteredAs: options.enteredAs } : {}),
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number; live?: true }>;
        refused: Map<number, { app: string; request: string }>;
        channels: Set<Channel>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
        applied(id: number, packed: Uint8Array): void;
        process(outcome: Outcome): void;
        gone(app: string, asOf: number): void;
        pendingKeys: unknown;
    };
    const answered = (id: number, answer: Answer) => {
        answers.set(id, answer);
        waiting.get(id)?.(answer);
    };
    inner.answer = (id, method, json) => answered(id, { method, value: JSON.parse(json) as unknown });
    // (A transaction that was applied is answered by one packed `Applied`, and by nothing written as JSON: noted as `applied`, with the members the record has.)
    inner.applied = (id, packed) => answered(id, { method: "applied", value: appliedOf(packed) });
    inner.pendingKeys = { suffix: async () => ({ actions: [], account: false, carrier: "" }), applied: () => undefined, failed: async () => undefined };
    /** A page of `app` the host has attached: carried by Home, or at the app's own address. */
    const page = (app: string, at: "home" | "own address" = "home") => {
        const sent: Payload[] = [];
        const channel: Channel = channelOf({ app, ...(at === "own address" ? {} : { shell: "home" }), page: true, send: (p) => void sent.push(p) });
        inner.channels.add(channel);
        return { channel, sent };
    };
    const answerTo = (id: number) => new Promise<Answer>((resolve) => (answers.has(id) ? resolve(answers.get(id)!) : void waiting.set(id, resolve)));
    let calls = 100;
    /** The plugin of the page's app asks the host to sign and send one action, inside the page's own call `root`. */
    const submitIn = (channel: Channel, root: number) => {
        if (inner.open.get(root)?.channel !== channel) inner.open.set(root, { channel, id: root });
        const id = ++calls;
        const args = { actions: [{ service: channel.app, method: "send", data: "010203" }], evidence: null, evidence_by: null };
        inner.hostCall(handedOut({ id, from: channel.app, app: channel.app, origin: channel.app, root, own: true, method: "submit", json: JSON.stringify(args), notification: false, confirm: false }));
        return answerTo(id);
    };
    /** `app`'s plugin sends a transaction of its own accord (no page's call at its root), as the broker stamps a `submit_under`. */
    const submitInBackground = (app: string) => {
        const id = ++calls;
        const args = { actions: [{ service: app, method: "cancel", data: "010203" }], evidence: null, evidence_by: null };
        inner.hostCall(handedOut({ id, from: app, app, origin: app, root: 0, own: false, method: "submit", json: JSON.stringify(args), notification: false, confirm: false, under: app, joined: [], permission: "cancel order 7 at its time" }));
        return answerTo(id);
    };
    /** The plugin ends the page's call `root`: with a failure's `text` (what the broker hands out when a plugin fails a request), or with `ok`. */
    const ended = (channel: Channel, root: number, how: { error: string } | { ok: unknown }) =>
        inner.process({
            error: null,
            request: 0,
            hostCalls: [],
            outside: [{ to: `${channel.app}/view`, from: channel.app, inReplyTo: root, method: "error" in how ? "error" : "ok", json: JSON.stringify("error" in how ? how.error : how.ok) }],
            log: [],
            nextDeadline: 0,
        } as unknown as Outcome);
    /** Every turn that was waiting has run. */
    const settled = async () => {
        for (let i = 0; i < 20; ++i) await Promise.resolve();
    };
    /** The node said the app has no client plugin any more (the host's own turn for it). */
    const gone = (app: string) => inner.gone(app, 12);
    /** A call `root` of the page is open at the plugin, with nothing asked of the host in it. */
    const opened = (channel: Channel, root: number) => void inner.open.set(root, { channel, id: root });
    /** A LIVE QUERY `root` of the page is open at the plugin. */
    const openedLive = (channel: Channel, root: number) => void inner.open.set(root, { channel, id: root, live: true });
    /** ANOTHER APP'S PLUGIN (`app`) asked for its view inside the page's call `root` and was not shown: what the host notes of it for the hop (host.ts `noteRefused`), put where it notes it. */
    const hopNoted = (root: number, app: string, request: string) => void inner.refused.set(root, { app, request });
    return { host, store, submitted, fates, page, submitIn, submitInBackground, ended, settled, gone, opened, openedLive, hopNoted };
};

/** The host's answer to the page's call `id`. */
const reply = (id: number, mark: NotEntered): Payload => ({ kind: "reply", id, ok: false, source: "host", code: "not-entered", message: `Not sent. ${mark.app} is not signed in as ${mark.account} in this browser.`, notEntered: mark });
/** A call answered as its plugin's own failure, as every failure the host has no word for. */
const plugins = (id: number, message: string): Payload => ({ kind: "reply", id, ok: false, source: "plugin", message });
/** Of what a page was sent: the answers to its calls, and every word that is the dock's. */
const answersAndWords = (sent: Payload[]) => sent.filter((p) => p.kind === "reply" || p.kind.startsWith("dock-"));

describe("the mark of a refusal because an app is not entered as the account (failure.ts)", () => {
    it("is read from the failure's mark", () => {
        const mark: NotEntered = { app: "tokens", account: "alice", why: "joined" };
        expect(notEnteredOf(markNotEntered(new Error("whatever it says"), mark))).toEqual(mark);
    });

    it("and from nothing else: the text of a failure says nothing, and what is no failure carries none", () => {
        for (const not of [new Error(PAGE), new Error(JOINED), new Error(STANDING), undefined, null]) expect(notEnteredOf(not), String(not)).toBeUndefined();
    });

    it("each of the three `why` is one, and an account's name may begin with a digit (the one shared rule for a name, and no other)", () => {
        for (const why of ["page", "joined", "standing"] as const) expect(asNotEntered({ app: "home", account: "1alice-2", why })).toEqual({ app: "home", account: "1alice-2", why });
    });

    it("ONLY THE THREE MEMBERS are taken: what else stands beside them is left out", () => {
        expect(asNotEntered({ app: "tokens", account: "alice", why: "page", enter: "https://elsewhere.example/", hop: "x" })).toEqual({ app: "tokens", account: "alice", why: "page" });
    });

    it("the mark on the failure is a copy: what the marker still holds changes nothing", () => {
        const kept = { app: "tokens", account: "alice", why: "page" as const };
        const failed = markNotEntered(new Error("x"), kept);
        (kept as { app: string }).app = "another";
        expect(notEnteredOf(failed)).toEqual({ app: "tokens", account: "alice", why: "page" });
    });

    it("A NAME THAT IS NO ACCOUNT'S NAME IS NO MARK, for the app as for the account", () => {
        for (const not of ["", "Tokens", "tok ens", "tokens/x", "tokens.example", "-tokens", "tokens-", "a".repeat(25), "https://elsewhere.example/", 7, null, undefined, { toString: () => "tokens" }]) {
            expect(asNotEntered({ app: not, account: "alice", why: "page" }), `app ${String(not)}`).toBeUndefined();
            expect(asNotEntered({ app: "tokens", account: not, why: "page" }), `account ${String(not)}`).toBeUndefined();
        }
    });

    it("ANOTHER `why` IS NO MARK", () => {
        for (const why of ["", "locked", "no-key", "Page", "own", 1, null, undefined]) expect(asNotEntered({ app: "tokens", account: "alice", why }), String(why)).toBeUndefined();
    });

    it("what is not a record is none", () => {
        for (const said of [null, undefined, 7, "page"]) expect(asNotEntered(said), String(said)).toBeUndefined();
    });

    it("A MARK ON A FAILURE THAT IS NOT ONE IN FORM is read as none", () => {
        for (const said of [{ app: "tokens", account: "alice", why: "signed-out" }, { app: "Tokens", account: "alice", why: "page" }, "tokens"])
            expect(notEnteredOf(Object.assign(new Error("x"), { notEntered: said })), JSON.stringify(said)).toBeUndefined();
    });
});

describe("the host's sentence", () => {
    it("is one, a fact and no remedy: the app and the account, by the fields", () => {
        expect([notEnteredWords({ app: "tokens", account: "alice" }), notEnteredWords({ app: "home", account: "bob-2" })]).toEqual([
            "Not sent. tokens is not signed in as alice in this browser.",
            "Not sent. home is not signed in as bob-2 in this browser.",
        ]);
    });
});

describe("A PAGE'S CALL WHOSE TRANSACTION WAS REFUSED BECAUSE AN APP IS NOT ENTERED AS THE ACCOUNT", () => {
    for (const [what, text, mark] of [
        ["the page's own session", PAGE, { app: "tokens", account: "alice", why: "page" }],
        ["a joined service's", JOINED, { app: "tokens", account: "alice", why: "joined" }],
        ["the keeper of a standing permission", STANDING, { app: "home", account: "alice", why: "standing" }],
    ] as const)
        for (const at of ["home", "own address"] as const)
            it(`${what}, ${at === "home" ? "IN HOME" : "AT ITS OWN ADDRESS"}: when the call ends in an error the page is answered by the HOST with the code, the one sentence and the fields; nothing before that, no other page is told anything, and NOTHING IS TOLD TO THE DOCK`, async () => {
                const h = made();
                const shop = h.page("shop", at);
                const other = h.page("chat", at);
                h.fates.push(refused(text, mark));
                // The plugin's `submit` is answered with the check's sentence, as before.
                expect(await h.submitIn(shop.channel, 7)).toEqual({ method: "error", value: text });
                expect(shop.sent).toEqual([]);
                h.ended(shop.channel, 7, { error: text });
                // (All that the page was sent: the one answer, and no word that is the dock's.)
                expect(shop.sent).toEqual([reply(7, mark)]);
                expect(other.sent).toEqual([]);
            });

    it("WHATEVER THE PLUGIN MADE OF THE REFUSAL: its own words for the failure are not what the page is told", async () => {
        const h = made();
        const shop = h.page("shop");
        const mark: NotEntered = { app: "tokens", account: "alice", why: "joined" };
        h.fates.push(refused(JOINED, mark));
        await h.submitIn(shop.channel, 7);
        h.ended(shop.channel, 7, { error: "shop: could not publish. Try again later." });
        expect(shop.sent).toEqual([reply(7, mark)]);
    });

    it("NO HOP IS OFFERED with it, and the note for one goes with the answer: where the call that ends so is also one another app's plugin asked for its view in, a later call of the same number that fails in those words is offered none", async () => {
        const h = made();
        const shop = h.page("shop", "own address");
        const mark: NotEntered = { app: "tokens", account: "alice", why: "joined" };
        const needs = "needs-user: tokens r1: approve this in tokens";
        h.fates.push(refused(JOINED, mark));
        await h.submitIn(shop.channel, 7);
        h.hopNoted(7, "tokens", "r1");
        h.ended(shop.channel, 7, { error: needs });
        h.opened(shop.channel, 7);
        h.ended(shop.channel, 7, { error: needs });
        expect(shop.sent).toEqual([reply(7, mark), plugins(7, needs)]);
    });

    it("A PLUGIN THAT ANSWERS ITS PAGE AS DONE after the refusal is not overruled; and the note went with that answer: a later call of the same number that fails is answered as itself", async () => {
        const h = made();
        const shop = h.page("shop");
        h.fates.push(refused(JOINED, { app: "tokens", account: "alice", why: "joined" }));
        await h.submitIn(shop.channel, 8);
        h.ended(shop.channel, 8, { ok: { queued: true } });
        expect(shop.sent).toEqual([{ kind: "reply", id: 8, ok: true, json: JSON.stringify({ queued: true }) }]);
        h.opened(shop.channel, 8);
        h.ended(shop.channel, 8, { error: "shop: no such item" });
        expect(shop.sent.slice(1)).toEqual([plugins(8, "shop: no such item")]);
    });

    it("THE PAGE'S NEXT CALL IS NOT ANSWERED WITH AN OLD NOTE: after the host's answer, a later call of the same number that fails for a reason of its own is answered as itself", async () => {
        const h = made();
        const shop = h.page("shop");
        const mark: NotEntered = { app: "tokens", account: "alice", why: "joined" };
        h.fates.push(refused(JOINED, mark));
        await h.submitIn(shop.channel, 7);
        h.ended(shop.channel, 7, { error: JOINED });
        h.opened(shop.channel, 7);
        h.ended(shop.channel, 7, { error: "shop: no such item" });
        expect(shop.sent).toEqual([reply(7, mark), plugins(7, "shop: no such item")]);
    });

    it("A REFUSAL THAT CARRIES NO MARK is the plugin's failure as it was: the text of a failure decides nothing, and a mark that is not one is none", async () => {
        const h = made();
        const shop = h.page("shop");
        const failures: unknown[] = [
            new Error(PAGE),
            new Error(JOINED),
            new Error(STANDING),
            Object.assign(new Error(JOINED), { notEntered: { app: "tokens", account: "alice", why: "signed-out" } }),
            Object.assign(new Error(JOINED), { notEntered: { app: "https://elsewhere.example/", account: "alice", why: "joined" } }),
        ];
        for (const [i, failure] of failures.entries()) {
            h.fates.push(async () => {
                throw failure;
            });
            await h.submitIn(shop.channel, 20 + i);
            h.ended(shop.channel, 20 + i, { error: (failure as Error).message });
        }
        expect(shop.sent).toEqual(failures.map((failure, i) => plugins(20 + i, (failure as Error).message)));
    });

    it("THE PAGE WENT before its call ended: nothing of the refusal is kept for a later call of the same number", async () => {
        const h = made();
        const shop = h.page("shop");
        h.fates.push(refused(JOINED, { app: "tokens", account: "alice", why: "joined" }));
        await h.submitIn(shop.channel, 7);
        h.host.detach(shop.channel);
        // A later call that the broker numbers 7 again, of another page, which fails for a reason of its own.
        const again = h.page("shop");
        h.opened(again.channel, 7);
        h.ended(again.channel, 7, { error: "shop: no such item" });
        expect(again.sent).toEqual([plugins(7, "shop: no such item")]);
    });

    it("THE APP'S PLUGIN LEFT THE NETWORK before the call ended (the page is told that, as it was): nothing of the refusal is kept for a later call of the same number", async () => {
        const h = made();
        const shop = h.page("shop");
        h.fates.push(refused(JOINED, { app: "tokens", account: "alice", why: "joined" }));
        await h.submitIn(shop.channel, 7);
        h.gone("shop");
        const again = h.page("shop");
        h.opened(again.channel, 7);
        h.ended(again.channel, 7, { error: "shop: no such item" });
        expect(answersAndWords(again.sent)).toEqual([plugins(7, "shop: no such item")]);
    });

    it("A LIVE QUERY'S OWN TRANSACTION notes nothing (a query stays open: it has no one answer to wait for): its end is its plugin's as it was, and a later call of its number is answered as itself", async () => {
        const h = made();
        const shop = h.page("shop");
        h.openedLive(shop.channel, 7);
        h.fates.push(refused(JOINED, { app: "tokens", account: "alice", why: "joined" }));
        expect(await h.submitIn(shop.channel, 7)).toEqual({ method: "error", value: JOINED });
        h.ended(shop.channel, 7, { error: "shop: the query is over" });
        // A later CALL that is numbered 7, and fails for a reason of its own.
        h.opened(shop.channel, 7);
        h.ended(shop.channel, 7, { error: "shop: no such item" });
        expect(shop.sent).toEqual([{ kind: "live-end", id: 7, message: "shop: the query is over" }, plugins(7, "shop: no such item")]);
    });

    it("WHERE THIS DEVICE ALSO COULD NOT SIGN in the same call, `key-needed` is answered as it always was, and the dock is told of the key as it always was; the other note went with that answer", async () => {
        const h = made();
        const shop = h.page("shop");
        h.fates.push(refused(JOINED, { app: "tokens", account: "alice", why: "joined" }));
        h.fates.push(async () => {
            throw markKeyNeeded(new Error(LOCKED), "locked");
        });
        // (The plugin tried twice inside the one call of its page: refused by the check, then by the vault.)
        expect(await h.submitIn(shop.channel, 7)).toEqual({ method: "error", value: JOINED });
        await h.submitIn(shop.channel, 7);
        h.ended(shop.channel, 7, { error: LOCKED });
        expect(shop.sent).toEqual([
            { kind: "reply", id: 7, ok: false, source: "host", code: "key-needed", message: "Not sent. Use your passkey for alice on this device, then do it again." },
            { kind: "dock-key-needed", session: 3, why: "locked" },
        ]);
        h.opened(shop.channel, 7);
        h.ended(shop.channel, 7, { error: "shop: no such item" });
        expect(shop.sent.slice(2)).toEqual([plugins(7, "shop: no such item")]);
    });
});

describe("A TRANSACTION SENT IN THE BACKGROUND that is refused so", () => {
    it("notes nothing (nobody pressed for it, and no page's call is at its root): no page is told anything, and a call that were numbered as the background's root (0, which the broker gives no call) is answered as itself", async () => {
        const h = made();
        await h.store.set(CHAIN, "alice", "ex", true, "Cancel your orders when they expire");
        const ex = h.page("ex");
        const other = h.page("tokens");
        h.fates.push(refused(PAGE, { app: "home", account: "alice", why: "page" }));
        // (It WAS handed on to be signed: the sentence is that of the signing step, which is the only one here that says it.)
        expect(await h.submitInBackground("ex")).toEqual({ method: "error", value: PAGE });
        await h.settled();
        expect([ex.sent, other.sent]).toEqual([[], []]);
        h.opened(ex.channel, 0);
        h.ended(ex.channel, 0, { error: "ex: nothing to cancel" });
        expect(ex.sent).toEqual([plugins(0, "ex: nothing to cancel")]);
    });
});

describe("THE HOST'S OWN CHECK refuses so (a host that can read the key store: `deps.enteredAs`)", () => {
    it("the plugin is told the check's sentence (no signing step is given one to say here: the transaction is handed on to nobody), and the page is answered from the mark the check put on its failure: in Home the dock's session, at its own address the page's app", async () => {
        for (const [at, app] of [["home", "home"], ["own address", "shop"]] as const) {
            const h = made({ enteredAs: async () => undefined });
            const shop = h.page("shop", at);
            const sentence = `not-signed-in: ${app} is not entered as alice in this browser`;
            expect(await h.submitIn(shop.channel, 7), at).toEqual({ method: "error", value: sentence });
            h.ended(shop.channel, 7, { error: `shop: could not publish: ${sentence}` });
            expect(shop.sent, at).toEqual([reply(7, { app, account: "alice", why: "page" })]);
        }
    });
});
