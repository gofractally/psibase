// @vitest-environment node
// "SIGN IN AGAIN", as a page is told it (gofractally/psibase#2892).
//
// The supervisor's signing step cannot sign where the account's vault is locked, or keeps no key the network takes
// for the account (../supervisor.ts, `vaultRequest` answered "locked" or "no-key"): it fails the transaction with
// a `needs-user:` text whose words are for the person. That is NOT another app's question: no app's plugin asked
// for its view, and there is no approval page to go to.
//
// WHAT THIS HOLDS: the page whose press made the transaction is answered with THAT SENTENCE, whole, as its plugin's
// failure, and with nothing else: no mark that sends it anywhere, and nothing after it. The same at an app's own
// address (the pages that live there by exception: ../../../DOCK-APPS.md) and in Home. So the words reach the
// person in the page they pressed in, whatever else the host does about approvals.
//
// (That Home hears it and leads to the passkey itself is gofractally/psibase#2905, not this test's.)
//
// No broker runs here: the host is handed the broker's host calls and outcomes as records.
import { describe, expect, it } from "vitest";

import type { HostCall, Outcome } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload, type SubmitRequest, type Submitted } from "./host";

/** The supervisor's own sentences (../supervisor.ts, the signing step), for the account `alice`. */
const LOCKED = "needs-user: alice's vault is locked. Use your passkey to unlock it, then try again.";
const NO_KEY = "needs-user: no key for alice is kept in this browser. Use your passkey to sign in to alice again, then try again.";

type Answer = { method: string; value: unknown };

const made = () => {
    /** What becomes of each transaction handed on to be signed, in turn. */
    const fates: ((request: SubmitRequest) => Promise<Submitted>)[] = [];
    const answers = new Map<number, Answer>();
    const waiting = new Map<number, (answer: Answer) => void>();
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        session: 3,
        submit: async (request: SubmitRequest) => fates.shift()!(request),
        query: async () => {
            throw new Error("the node is asked nothing here");
        },
        headStamp: async () => 12,
        now: () => 1_800_000_000_000,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number }>;
        channels: Set<Channel>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
        process(outcome: Outcome): void;
        pendingKeys: unknown;
    };
    inner.answer = (id, method, json) => {
        const answer = { method, value: JSON.parse(json) as unknown };
        answers.set(id, answer);
        waiting.get(id)?.(answer);
    };
    inner.pendingKeys = { suffix: async () => ({ actions: [], account: false, carrier: "" }), applied: () => undefined, failed: async () => undefined };
    /** A page of `app` the host has attached: at the app's own address, or carried by Home. */
    const page = (app: string, at: "own address" | "home") => {
        const sent: Payload[] = [];
        const channel: Channel = { app, ...(at === "home" ? { shell: "home" } : {}), page: true, send: (p) => void sent.push(p) };
        inner.channels.add(channel);
        return { channel, sent };
    };
    /** The plugin of the page's app asks the host to sign and send, inside the page's own call `root`. */
    const submitIn = (channel: Channel, root: number) => {
        inner.open.set(root, { channel, id: root });
        const id = 100 + root;
        const args = { actions: [{ service: channel.app, method: "send", data: "010203" }], evidence: null, evidence_by: null };
        inner.hostCall({ id, from: channel.app, app: channel.app, origin: channel.app, root, own: true, method: "submit", json: JSON.stringify(args), notification: false, confirm: false } as unknown as HostCall);
        return new Promise<Answer>((resolve) => (answers.has(id) ? resolve(answers.get(id)!) : void waiting.set(id, resolve)));
    };
    /** The plugin ends the page's call `root` with `text` (what the broker hands out when a plugin fails a request). */
    const failed = (channel: Channel, root: number, text: string) =>
        inner.process({ error: null, request: 0, hostCalls: [], outside: [{ to: `${channel.app}/view`, from: channel.app, inReplyTo: root, method: "error", json: JSON.stringify(text) }], log: [], nextDeadline: 0 } as unknown as Outcome);
    return { host, fates, page, submitIn, failed };
};

describe('"SIGN IN AGAIN" from the signing step reaches the page that pressed, in words', () => {
    for (const at of ["own address", "home"] as const)
        for (const [what, sentence] of [
            ["the vault is locked", LOCKED],
            ["no key is kept in this browser", NO_KEY],
        ] as const)
            it(`${what}, the page ${at === "home" ? "in Home" : "at its own address"}: its plugin is told the sentence, and the page is answered with the sentence as the plugin's failure and nothing else`, async () => {
                const h = made();
                const wallet = h.page("tokens", at);
                h.fates.push(async () => {
                    throw new Error(sentence);
                });
                // The plugin's `submit` is answered with the supervisor's sentence, not a word changed.
                expect(await h.submitIn(wallet.channel, 7)).toEqual({ method: "error", value: sentence });
                // The plugin fails the page's call with it (a client plugin hands its host's failure on).
                h.failed(wallet.channel, 7, sentence);
                // THE PAGE: one answer, the plugin's failure, whose message is the sentence. No other field.
                expect(wallet.sent).toEqual([{ kind: "reply", id: 7, ok: false, source: "plugin", message: sentence }]);
            });
});
