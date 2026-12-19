// @vitest-environment node
// WHAT THIS ORIGIN'S PAGES SAY TO ITS HOSTS ABOUT WHAT THEY SEND (signed-log.ts `noteSending`, `answerFolds`; the
// channel `HOST_SIGNED_SENDING`), on the platform's own BroadcastChannel: a host hears what is being sent before the
// page that sends it can answer anything, and a page asked to move its notes to the rows says when it has.
import { afterEach, describe, expect, it, vi } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { KIND_HISTORY } from "./codec";
import { type Elsewhere, LAST_MS, appliedReader, saidChannel } from "./signed-applied";
import { NOTED_BYTES, SAID_BYTES, type SignedSaid, answerFolds, fromBase64, noteSending, setFold, stateOf } from "./signed-log";
import { memorySigned, readSent } from "./signed-rows";
import { HOST_SIGNED_SENDING } from "./storage-keys";
import { packSignedTransaction, packTransaction } from "./transaction";

const signed = (size = 3) => {
    const tx = packTransaction([{ sender: "alice", service: "tokens", method: "transfer", data: new Uint8Array(size).fill(7) }], { expiration: 1_800_000_000n, refBlockSuffix: 1, flags: 0, refBlockIndex: 7 }, []);
    const bytes = packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]);
    return { bytes, id: readSent(bytes).id };
};

// The node's event, as signed-applied.test.ts makes it.
const { record, field, list, tuple, bool, bytes, u64, fixedBytes } = psio;
const UiEventBody = record("UiEventBody", { service: u64, type: u64, data: field(bytes, { max: 2048 }) });
const Args = tuple(record("Audience", { readers: list(u64), everyone: bool }), fixedBytes(32));
const eventBody = (id: string) => {
    const args = Args.encode([{ readers: [accountNumber("alice")], everyone: false }, Uint8Array.from(id.match(/../g)!, (h) => parseInt(h, 16))]);
    const data = new Uint8Array(8 + args.length);
    new DataView(data.buffer).setBigUint64(0, psio.methodToNumber("applied"), true);
    data.set(args, 8);
    return UiEventBody.encode({ service: accountNumber("transact"), type: (BigInt(KIND_HISTORY) << 56n) | 2n, data });
};

const open: BroadcastChannel[] = [];
const stops: (() => void)[] = [];
/** Another context's end of the channel: what it hears. */
const listener = () => {
    const end = new BroadcastChannel(HOST_SIGNED_SENDING);
    open.push(end);
    const heard: SignedSaid[] = [];
    end.addEventListener("message", (event) => void heard.push((event as MessageEvent).data as SignedSaid));
    return { end, heard };
};
afterEach(() => {
    for (const end of open.splice(0)) end.close();
    for (const stop of stops.splice(0)) stop();
    setFold(undefined);
});

describe("a page says what it is about to send", () => {
    it("as the note is written, with the bytes: another context reads the transaction's id from them", async () => {
        const host = listener();
        const { bytes, id } = signed();
        const sent = noteSending(bytes, { path: "plugin", app: "wallet" }, "https://transact.net.example/push_transaction", 1000)!;
        await vi.waitFor(() => expect(host.heard).toHaveLength(1));
        const said = host.heard[0] as Extract<SignedSaid, { sending: string }>;
        expect(said.sending).toBe(sent.name);
        expect(said.note).toMatchObject({ v: 1, at: 1000, path: "plugin", app: "wallet", size: bytes.length });
        expect(said.bytes).toBeUndefined();
        expect(readSent(fromBase64(said.note.bytes!)).id).toBe(id);
    });
    it("a transaction too large for a note is said with its bytes beside it; one above the bound of that, by its note alone", async () => {
        const host = listener();
        const large = signed(NOTED_BYTES + 10);
        noteSending(large.bytes, { path: "plugin" });
        await vi.waitFor(() => expect(host.heard).toHaveLength(1));
        const said = host.heard[0] as Extract<SignedSaid, { sending: string }>;
        expect(said.note.bytes).toBeUndefined();
        expect(readSent(said.bytes!).id).toBe(large.id);
        noteSending(new Uint8Array(SAID_BYTES + 1), { path: "plugin" });
        await vi.waitFor(() => expect(host.heard).toHaveLength(2));
        expect((host.heard[1] as Extract<SignedSaid, { sending: string }>).bytes).toBeUndefined();
    });
    it("A SERVICE'S CODE SET FROM A PAGE (megabytes, and under what a node takes in a request) is said with its bytes: a host knows its id", async () => {
        const host = listener();
        const code = signed(3 * 1024 * 1024);
        expect(code.bytes.length).toBeGreaterThan(3 * 1024 * 1024);
        expect(code.bytes.length).toBeLessThan(SAID_BYTES);
        noteSending(code.bytes, { path: "plugin" });
        await vi.waitFor(() => expect(host.heard).toHaveLength(1));
        expect(readSent((host.heard[0] as Extract<SignedSaid, { sending: string }>).bytes!).id).toBe(code.id);
    });
    it("a channel that cannot be posted to stops no push: the note is written all the same", () => {
        const { bytes } = signed();
        const post = vi.spyOn(BroadcastChannel.prototype, "postMessage").mockImplementation(() => {
            throw new Error("closed");
        });
        const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
        try {
            expect(noteSending(bytes, { path: "plugin" })).toBeDefined();
        } finally {
            post.mockRestore();
            warned.mockRestore();
        }
    });
});

describe("a page asked to move its notes to the rows", () => {
    it("does, and says so with the number it was asked by; what is not an asking is not answered", async () => {
        let folds = 0;
        setFold(async () => void ++folds);
        stops.push(answerFolds());
        const host = listener();
        host.end.postMessage({ fold: 41 } satisfies SignedSaid);
        await vi.waitFor(() => expect(host.heard).toEqual([{ folded: 41 }]));
        expect(folds).toBe(1);
        host.end.postMessage({ folded: 41 } satisfies SignedSaid);
        host.end.postMessage({ fold: "x" });
        host.end.postMessage(null);
        host.end.postMessage({ fold: 42 } satisfies SignedSaid);
        await vi.waitFor(() => expect(host.heard).toEqual([{ folded: 41 }, { folded: 42 }]));
        expect(folds).toBe(2);
    });
    it("a fold that failed is not said to be done", async () => {
        const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
        let fail = true;
        setFold(async () => {
            if (fail) throw new Error("the database is being removed");
        });
        stops.push(answerFolds());
        const host = listener();
        host.end.postMessage({ fold: 51 } satisfies SignedSaid);
        // (Asked again, and it works: only that one is answered, so the first was not.)
        await new Promise((r) => setTimeout(r, 20));
        fail = false;
        host.end.postMessage({ fold: 52 } satisfies SignedSaid);
        await vi.waitFor(() => expect(host.heard).toEqual([{ folded: 52 }]));
        warned.mockRestore();
    });
});

describe("from the page's saying to the host's finding, on the platform's channel", () => {
    it("WHAT A PAGE SAID IT IS SENDING IS NOT CALLED ANOTHER'S, and what nobody said is, once a page has answered the asking", async () => {
        const store = memorySigned();
        const told: Elsewhere[] = [];
        const reader = appliedReader({ chain: "c0ffee", account: "alice", number: accountNumber("alice"), store, now: () => Date.now(), setTimeout: (run, ms) => setTimeout(run, Math.min(ms, 30)), channel: saidChannel(), elsewhere: (found) => void told.push(found), log: () => undefined });
        stops.push(() => reader.end());
        setFold(async () => undefined);
        stops.push(answerFolds());
        const mine = signed(5);
        noteSending(mine.bytes, { path: "plugin", app: "wallet" });
        // (The host has heard it by the time the node could have answered anything.)
        await new Promise((r) => setTimeout(r, 20));
        const other = signed(6);
        const body = (id: string) => eventBody(id);
        reader.listener.event(700, body(mine.id));
        reader.listener.event(700, body(other.id));
        await vi.waitFor(() => expect(told.map((found) => found.id)).toEqual([other.id]));
        await reader.settled();
        expect(told).toHaveLength(1);
        expect(LAST_MS).toBeGreaterThan(0);
    });
});

describe("a row's one word, with the chain's event", () => {
    it("a transaction the event named is in a block whatever its push was answered; only an answer says final", () => {
        const applied = { block: 9, at: 1 };
        const ok = (level: string) => ({ at: 1, status: 200, level, outcome: "ok", block: { number: 9, id: "ab".repeat(32) } });
        expect(stateOf({})).toBe("sent");
        expect(stateOf({ applied })).toBe("in-block");
        expect(stateOf({ applied, answer: { at: 1, status: 0 } })).toBe("in-block");
        expect(stateOf({ applied, answer: { at: 1, status: 503, outcome: "wait_ended" } })).toBe("in-block");
        expect(stateOf({ applied, answer: { at: 1, status: 200, level: "none", outcome: "ok" } })).toBe("in-block");
        expect(stateOf({ applied, answer: { at: 1, status: 500, outcome: "trial_failed" } })).toBe("in-block");
        expect(stateOf({ applied, answer: ok("block") })).toBe("in-block");
        expect(stateOf({ applied, answer: ok("final") })).toBe("final");
        expect(stateOf({ answer: { at: 1, status: 500, outcome: "trial_failed" } })).toBe("not-in");
    });
});
