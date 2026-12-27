// @vitest-environment node
// THIS DEVICE CANNOT SIGN FOR THE ACCOUNT (gofractally/psibase#2905), in the host (host.ts).
//
// The supervisor's signing step cannot sign where the account's vault is locked, or keeps no key the network takes
// for the account (../supervisor.ts `hostSubmit`: the vault's frame answered "locked" or "no-key"). Its failure says
// which by a MARK (./failure.ts `markKeyNeeded`), never by its text. What the host does with it:
//
//   - THE PAGE whose call it was is answered by the host itself, whatever the plugin made of the refusal: the code
//     `key-needed` and one sentence that says nothing was sent and that it can be done again. No `needs-user:`.
//   - THE DOCK is told on that page's channel, AFTER the page was answered and on no other channel: `dock-key-needed`
//     with why, and the vault's own request where there is one. A page at its own address has no dock: nobody is told.
//   - NOT FOR A TRANSACTION SENT IN THE BACKGROUND: nobody pressed for it.
//   - NOTHING IS KEPT TO BE SENT LATER: the refused transaction was handed on once and is handed on never again.
//   - A TRANSACTION SIGNED on this device for a page the dock carries is said to the dock (`why: ""`), EVERY TIME, on
//     that page's channel: what the dock's "once" is let go by (Home key-round.ts). The host keeps no count of it: it
//     is shared by tabs, and "once" is each tab's dock's to hold.
//
// No broker runs here: the host is handed the broker's host calls and outcomes as records. (The stand-in is the one of
// the host's test of what a page is told when it must sign in again, and of host-background.test.ts.)
import { frame, unpackAnswer } from "./service-fixture";
import { describe, expect, it } from "vitest";

import { memoryBackground } from "./background-store";
import type { HostCall, Outcome } from "./broker";
import { asKeyNeeded, keyNeededOf, markKeyNeeded, markSent } from "./failure";
import { type Channel, ClientHost, type HostDeps, type Payload, type SubmitRequest, type Submitted, keyNeededWords } from "./host";

const CHAIN = "c0ffee";
/** The supervisor's own sentences (../supervisor.ts, the signing step), for the account `alice`: what the plugin is told. */
const LOCKED = "needs-user: alice's vault is locked. Use your passkey to unlock it, then try again.";
const NO_KEY = "needs-user: no key for alice is kept in this browser. Use your passkey to sign in to alice again, then try again.";
/** What the page is told. */
const SENTENCE = "Not sent. Use your passkey for alice on this device, then do it again.";
/** A request of the vault's frame, in the form of one. */
const ENTER = "rq.A_b~c-9";

type Answer = { method: string; value: unknown };
type Timer = { run: () => void; cleared: boolean };

/** The vault would not sign: the failure of the signing step, with its mark. */
const refused = (text: string, why: "locked" | "no-key", enter?: string) => async (): Promise<Submitted> => {
    throw markKeyNeeded(new Error(text), why, enter);
};

const made = () => {
    const store = memoryBackground();
    /** Every transaction handed on to be signed, in turn. */
    const submitted: SubmitRequest[] = [];
    /** What becomes of each, in turn. None said: applied in block 12. */
    const fates: ((request: SubmitRequest) => Promise<Submitted>)[] = [];
    const timers: Timer[] = [];
    const answers = new Map<number, Answer>();
    const waiting = new Map<number, (answer: Answer) => void>();
    const host = new ClientHost({
        user: "alice",
        chain: CHAIN,
        session: 3,
        submit: async (request: SubmitRequest) => (submitted.push(request), (fates.shift() ?? (async () => ({ id: "tx", block: 12 })))(request)),
        query: async () => {
            throw new Error("the node is asked nothing here");
        },
        headStamp: async () => 12,
        now: () => 1_800_000_000_000,
        setTimeout: (run: () => void) => {
            const timer = { run, cleared: false };
            timers.push(timer);
            return timer;
        },
        clearTimeout: (handle: unknown) => {
            if (handle) (handle as Timer).cleared = true;
        },
        log: () => undefined,
        backgroundStore: store,
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number; live?: true }>;
        channels: Set<Channel>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, body: string | Uint8Array): void;
        process(outcome: Outcome): void;
        gone(app: string, asOf: number): void;
        pendingKeys: unknown;
    };
    inner.answer = (id, method, body) => {
        const answer = { method, value: unpackAnswer(inner, id, method, body) as unknown };
        answers.set(id, answer);
        waiting.get(id)?.(answer);
    };
    inner.pendingKeys = { suffix: async () => ({ actions: [], account: false, carrier: "" }), applied: () => undefined, failed: async () => undefined };
    /** A page of `app` the host has attached: carried by Home, at the app's own address, or the terminal page's channel in Home. */
    const page = (app: string, at: "home" | "own address" | "terminal in home" = "home") => {
        const sent: Payload[] = [];
        const channel: Channel = { app, ...(at === "own address" ? {} : { shell: "home" }), ...(at === "terminal in home" ? { terminal: true } : {}), page: true, send: (p) => void sent.push(p) };
        inner.channels.add(channel);
        return { channel, sent };
    };
    const answerTo = (id: number) => new Promise<Answer>((resolve) => (answers.has(id) ? resolve(answers.get(id)!) : void waiting.set(id, resolve)));
    /** The plugin of the page's app asks the host to sign and send one action `method`, inside the page's own call `root`. */
    const submitIn = (channel: Channel, root: number, method = "send") => {
        if (inner.open.get(root)?.channel !== channel) inner.open.set(root, { channel, id: root });
        const id = 100 + root;
        const args = { actions: [{ service: channel.app, method, data: "010203" }], evidence: null, evidence_by: null };
        inner.hostCall({ id, from: channel.app, app: channel.app, origin: channel.app, root, own: true, method: "submit", ...frame("submit",args), notification: false, confirm: false } as unknown as HostCall);
        return answerTo(id);
    };
    /** `app`'s plugin sends a transaction of its own accord (no page's call at its root), as the broker stamps a `submit_under`. */
    const submitInBackground = (app: string) => {
        const id = 900;
        const args = { actions: [{ service: app, method: "cancel", data: "010203" }], evidence: null, evidence_by: null };
        inner.hostCall({ id, from: app, app, origin: app, root: 0, own: false, method: "submit", ...frame("submit",args), notification: false, confirm: false, under: app, joined: [], fuel: 0, permission: "cancel order 7 at its time" } as unknown as HostCall);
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
    /** A call `root` of the page is open at the plugin (as `submitIn` opens one), with nothing asked of the host in it. */
    const opened = (channel: Channel, root: number) => void inner.open.set(root, { channel, id: root });
    /** A LIVE QUERY `root` of the page is open at the plugin, and may act (the frame did not say it only reads). */
    const openedLive = (channel: Channel, root: number) => void inner.open.set(root, { channel, id: root, live: true });
    return { host, store, submitted, fates, timers, page, submitIn, submitInBackground, ended, settled, gone, opened, openedLive };
};

/** Of what a page was sent: the answers to its calls, and the dock's word. */
const answersAndWords = (sent: Payload[]) => sent.filter((p) => p.kind === "reply" || p.kind === "dock-key-needed");

const reply = (id: number): Payload => ({ kind: "reply", id, ok: false, source: "host", code: "key-needed", message: SENTENCE });
const word = (why: "locked" | "no-key" | "", enter?: string): Payload => ({ kind: "dock-key-needed", session: 3, why, ...(enter ? { enter } : {}) });

describe("the mark of a signing the vault refused (failure.ts)", () => {
    it("is read from the failure and from nothing else: its text says nothing, and a mark that is not one is none", () => {
        expect(keyNeededOf(markKeyNeeded(new Error("whatever it says"), "locked"))).toEqual({ why: "locked" });
        expect(keyNeededOf(markKeyNeeded(new Error("whatever it says"), "no-key", ENTER))).toEqual({ why: "no-key", enter: ENTER });
        expect(keyNeededOf(new Error(LOCKED))).toBeUndefined();
        expect(keyNeededOf(new Error(NO_KEY))).toBeUndefined();
        expect(keyNeededOf(LOCKED)).toBeUndefined();
        expect(keyNeededOf(Object.assign(new Error("x"), { keyNeeded: { why: "signed-out" } }))).toBeUndefined();
        expect(keyNeededOf(Object.assign(new Error("x"), { keyNeeded: "locked" }))).toBeUndefined();
    });

    it("the vault's request is passed on only in the form of one", () => {
        expect(asKeyNeeded({ why: "no-key", enter: ENTER })).toEqual({ why: "no-key", enter: ENTER });
        for (const not of ["", "a b", "https://elsewhere.example/x", "a".repeat(513), 7, null, { toString: () => ENTER }]) expect(asKeyNeeded({ why: "no-key", enter: not })).toEqual({ why: "no-key" });
    });
});

describe("A PAGE'S CALL THAT COULD NOT BE SIGNED ON THIS DEVICE", () => {
    for (const [what, text, why, enter] of [
        ["the vault is locked", LOCKED, "locked", undefined],
        ["no key the network takes is kept", NO_KEY, "no-key", undefined],
        ["no key, where the browser keeps the vault apart: the vault's request goes with it", NO_KEY, "no-key", ENTER],
    ] as const)
        it(`IN HOME, ${what}: the page is answered \`key-needed\` in the host's sentence, THEN the dock is told on that page's channel and no other`, async () => {
            const h = made();
            const wallet = h.page("tokens");
            const other = h.page("chat");
            h.fates.push(refused(text, why, enter));
            // The plugin's `submit` is answered with the supervisor's sentence, as before.
            expect(await h.submitIn(wallet.channel, 7)).toEqual({ method: "error", value: text });
            // NOBODY IS TOLD ANYTHING BEFORE THE PAGE'S CALL IS ANSWERED: the dock is not moved from under a call that waits.
            expect(wallet.sent).toEqual([]);
            h.ended(wallet.channel, 7, { error: text });
            expect(wallet.sent).toEqual([reply(7), word(why, enter)]);
            expect(other.sent).toEqual([]);
            // (No `needs-user:` reaches a person on this road.)
            expect(JSON.stringify(wallet.sent)).not.toContain("needs-user");
            expect(SENTENCE).toBe(keyNeededWords("alice"));
        });

    it("WHATEVER THE PLUGIN MADE OF THE REFUSAL: its own words for the failure are not what the page is told; a plugin that answers its page as done is not overruled, and the dock is told all the same", async () => {
        const h = made();
        const wallet = h.page("tokens");
        h.fates.push(refused(LOCKED, "locked"));
        await h.submitIn(wallet.channel, 7);
        h.ended(wallet.channel, 7, { error: `tokens: the transfer failed: ${LOCKED}` });
        expect(wallet.sent).toEqual([reply(7), word("locked")]);
        h.fates.push(refused(NO_KEY, "no-key"));
        await h.submitIn(wallet.channel, 8);
        h.ended(wallet.channel, 8, { ok: { queued: true } });
        expect(wallet.sent.slice(2)).toEqual([{ kind: "reply", id: 8, ok: true, json: JSON.stringify({ queued: true }) }, word("no-key")]);
    });

    it("AT ITS OWN ADDRESS, and on the terminal page's channel in Home: the same answer, and NOBODY is told (no dock is above the one; the other is not a page the dock leads for)", async () => {
        for (const at of ["own address", "terminal in home"] as const) {
            const h = made();
            const wallet = h.page("tokens", at);
            h.fates.push(refused(NO_KEY, "no-key", ENTER));
            expect(await h.submitIn(wallet.channel, 7)).toEqual({ method: "error", value: NO_KEY });
            h.ended(wallet.channel, 7, { error: NO_KEY });
            expect(wallet.sent, at).toEqual([reply(7)]);
        }
    });

    it("A REFUSAL THAT CARRIES NO MARK is the plugin's failure as it was, in Home too: the text of a failure decides nothing", async () => {
        const h = made();
        const wallet = h.page("tokens");
        // (The supervisor's other `needs-user`, and the same two sentences with no mark on them.)
        const texts = ["needs-user: this needs a question the supervisor cannot ask from here", LOCKED, NO_KEY, "host: the vault could not be reached"];
        for (const [i, text] of texts.entries()) {
            h.fates.push(async () => {
                throw new Error(text);
            });
            expect(await h.submitIn(wallet.channel, 20 + i)).toEqual({ method: "error", value: text });
            h.ended(wallet.channel, 20 + i, { error: text });
        }
        expect(wallet.sent).toEqual(texts.map((text, i) => ({ kind: "reply", id: 20 + i, ok: false, source: "plugin", message: text })));
    });

    it("THE PAGE WENT before its call ended: nobody is told, and nothing of the refusal is kept for a later call of the same number", async () => {
        const h = made();
        const wallet = h.page("tokens");
        h.fates.push(refused(LOCKED, "locked"));
        await h.submitIn(wallet.channel, 7);
        h.host.detach(wallet.channel);
        h.ended(wallet.channel, 7, { error: LOCKED });
        expect(wallet.sent).toEqual([]);
        // A later call that the broker numbers 7 again, of another page, which fails for a reason of its own.
        const again = h.page("tokens");
        h.fates.push(async () => {
            throw new Error("host: the vault could not be reached");
        });
        await h.submitIn(again.channel, 7);
        h.ended(again.channel, 7, { error: "host: the vault could not be reached" });
        expect(again.sent).toEqual([{ kind: "reply", id: 7, ok: false, source: "plugin", message: "host: the vault could not be reached" }]);
    });

    it("A LIVE QUERY'S OWN TRANSACTION (a query stays open: it has no one answer to wait for) is as it was: nothing is noted for it, nobody is told, and a later call of its number is answered as itself", async () => {
        const h = made();
        const wallet = h.page("tokens");
        h.openedLive(wallet.channel, 7);
        h.fates.push(refused(LOCKED, "locked"));
        expect(await h.submitIn(wallet.channel, 7)).toEqual({ method: "error", value: LOCKED });
        // (The query's end is its plugin's, in its plugin's words, as before this piece: a limit, ../../../DOCK-APPS.md.)
        h.ended(wallet.channel, 7, { error: "tokens: the query is over" });
        expect(wallet.sent).toEqual([{ kind: "live-end", id: 7, message: "tokens: the query is over" }]);
        // A later CALL that is numbered 7, and fails for a reason of its own.
        h.opened(wallet.channel, 7);
        h.ended(wallet.channel, 7, { error: "tokens: no such token" });
        expect(wallet.sent.slice(1)).toEqual([{ kind: "reply", id: 7, ok: false, source: "plugin", message: "tokens: no such token" }]);
    });

    it("THE APP'S PLUGIN LEFT THE NETWORK before the call ended: the page is told that, nobody is told of the key, and nothing of the refusal is kept for a later call of the same number", async () => {
        const h = made();
        const wallet = h.page("tokens");
        h.fates.push(refused(LOCKED, "locked"));
        await h.submitIn(wallet.channel, 7);
        h.gone("tokens");
        expect(answersAndWords(wallet.sent)).toEqual([{ kind: "reply", id: 7, ok: false, source: "host", code: "unavailable", message: "tokens has no client plugin" }]);
        // A later call that is numbered 7 again, and fails for a reason of its own.
        const again = h.page("tokens");
        h.opened(again.channel, 7);
        h.ended(again.channel, 7, { error: "tokens: no such token" });
        expect(answersAndWords(again.sent)).toEqual([{ kind: "reply", id: 7, ok: false, source: "plugin", message: "tokens: no such token" }]);
    });
});

describe("A TRANSACTION SENT IN THE BACKGROUND that the vault refuses to sign", () => {
    it("tells the dock NOTHING (nobody pressed for it): no word on the page it would have been signed through, and none on any other", async () => {
        const h = made();
        await h.store.set(CHAIN, "alice", "ex", true, "Cancel your orders when they expire");
        const ex = h.page("ex");
        const other = h.page("tokens");
        h.fates.push(refused(LOCKED, "locked"));
        expect(await h.submitInBackground("ex")).toEqual({ method: "error", value: LOCKED });
        // (It WAS handed on to be signed, through the app's open page: the refusal is the vault's, not the rule's.)
        expect(h.submitted.map((r) => [r.channel === ex.channel, r.background !== undefined])).toEqual([[true, true]]);
        await h.settled();
        expect(ex.sent).toEqual([]);
        expect(other.sent).toEqual([]);
    });

    it("and one that IS signed is not said to the dock as signed: the dock's `once` is let go by what the person made, never by what an app sent of its own accord", async () => {
        const h = made();
        await h.store.set(CHAIN, "alice", "ex", true, "Cancel your orders when they expire");
        const ex = h.page("ex");
        expect((await h.submitInBackground("ex")).method).toBe("ok");
        await h.settled();
        // (The dock WAS told of the transaction itself, as of every one sent in the background.)
        expect(ex.sent.map((p) => p.kind)).toEqual(["dock-background-acted"]);
        // The person's own, next: THAT is said, and it is the only one that is.
        await h.submitIn(ex.channel, 1);
        expect(answersAndWords(ex.sent)).toEqual([word("")]);
    });
});

describe("NOTHING IS SENT AGAIN BY ITSELF", () => {
    it("the refused transaction was handed on once; when the device signs again (the next transaction is signed and applied) ONLY that next one is handed on, and nothing waits on a clock to send the first", async () => {
        const h = made();
        const wallet = h.page("tokens");
        h.fates.push(refused(NO_KEY, "no-key"));
        await h.submitIn(wallet.channel, 7, "first");
        h.ended(wallet.channel, 7, { error: NO_KEY });
        const timersAfterRefusal = h.timers.filter((t) => !t.cleared).length;
        // (The person has been through the passkey round: the vault signs.)
        expect(await h.submitIn(wallet.channel, 8, "second")).toEqual({ method: "ok", value: { id: "tx", block: { number: 12, id: "" } } });
        h.ended(wallet.channel, 8, { ok: null });
        await h.settled();
        // (Every timer the host set is run: none of them sends anything.)
        for (const timer of h.timers) if (!timer.cleared) timer.run();
        await h.settled();
        expect(h.submitted.map((r) => r.actions.map((a) => a.method))).toEqual([["first"], ["second"]]);
        expect(timersAfterRefusal).toBe(0);
    });
});

describe("A TRANSACTION OF THE ACCOUNT WAS SIGNED: what the dock's `once` is let go by", () => {
    it("is said on the page's channel in Home FOR EVERY transaction the person made there that this device signed. THE HOST KEEPS NO COUNT: it is shared by tabs, and another tab's dock hears of its own whatever the first tab's heard", async () => {
        const h = made();
        const wallet = h.page("tokens");
        // (The same host serves another tab: that tab's dock carries a page of the same app on a channel of its own.)
        const inAnotherTab = h.page("tokens");
        await h.submitIn(wallet.channel, 1);
        await h.submitIn(wallet.channel, 2);
        expect(wallet.sent).toEqual([word(""), word("")]);
        // (On the channel of the page it was made in, and on no other.)
        expect(inAnotherTab.sent).toEqual([]);
        await h.submitIn(inAnotherTab.channel, 3);
        expect(inAnotherTab.sent).toEqual([word("")]);
        expect(wallet.sent).toEqual([word(""), word("")]);
    });

    it("WHERE THE VAULT REFUSED, nothing is said as signed: the refusal's own word after the page's answer, and no other; the next one that is signed is said as every one is", async () => {
        const h = made();
        const wallet = h.page("tokens");
        h.fates.push(refused(LOCKED, "locked"));
        await h.submitIn(wallet.channel, 3);
        h.ended(wallet.channel, 3, { error: LOCKED });
        expect(wallet.sent).toEqual([reply(3), word("locked")]);
        await h.submitIn(wallet.channel, 4);
        expect(wallet.sent.slice(2)).toEqual([word("")]);
    });

    it("SIGNED AND SENT, THEN REFUSED BY THE NETWORK counts (it was signed); a transaction refused before it was signed does not", async () => {
        const h = made();
        const wallet = h.page("tokens");
        h.fates.push(async () => {
            throw new Error("host: the check refused it");
        });
        await h.submitIn(wallet.channel, 1);
        expect(wallet.sent).toEqual([]);
        h.fates.push(async () => {
            throw markSent(new Error("chain: the transfer was refused"));
        });
        expect(await h.submitIn(wallet.channel, 3)).toEqual({ method: "error", value: "chain: the transfer was refused" });
        expect(wallet.sent).toEqual([word("")]);
    });

    it("NOT ON A CHANNEL THE DOCK DOES NOT CARRY: a page at its own address, and the terminal page's channel in Home, are told nothing of what was signed in them", async () => {
        for (const at of ["own address", "terminal in home"] as const) {
            const h = made();
            const page = h.page("tokens", at);
            expect((await h.submitIn(page.channel, 2)).method, at).toBe("ok");
            expect(page.sent, at).toEqual([]);
        }
    });
});
