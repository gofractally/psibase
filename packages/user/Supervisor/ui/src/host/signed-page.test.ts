// @vitest-environment node
// WHAT A CONTEXT'S PASSES FOR PROOFS ARE MADE WITH (signed-page.ts): a `/host.html` document, where who is signed in
// changes, and a host's worker, where it does not. The passes are the real ones (signed-proofs.ts), the store is in
// memory, and the node is a function that writes down what it is asked.
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex as hex } from "@noble/hashes/utils";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Note } from "./signed-log";
import { type EnteredPage, documentProofs, workerProofs } from "./signed-page";
import { type AskDeps, askSoon, packRequest, readRequest, setProofsPage } from "./signed-proofs";
import { memorySigned, rowOf } from "./signed-rows";
import { packSignedTransaction, packTransaction } from "./transaction";
import { named } from "../test/named";

const CHAIN = "c0ffee";
const ADDRESS = "https://transact.net.example/tx_proof";
const HOME = "https://home.net.example";
const TAPOS = { expiration: 1_800_000_000n, flags: 0, refBlockIndex: 7, claimBudget: 0x2000 };
/** The n-th transaction `sender` sent, never answered: its id, and its row (sent at 1000 + n: a higher n is a newer row). */
const sentBy = (sender: string, n: number) => {
    const tx = packTransaction(named([{ sender, service: "tokens", method: "transfer", data: Uint8Array.of(n) }]), TAPOS, []);
    const bytes = packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]);
    const note: Note = { v: 1, at: 1000 + n, to: "", size: bytes.length, path: "plugin" };
    return { id: hex(sha256(tx)), row: rowOf(`${sender}${n}`, note, bytes, 2000) };
};
const [A1, A2, A3, B1] = [sentBy("alice", 1), sentBy("alice", 2), sentBy("alice", 3), sentBy("bob", 1)];
const storeOf = async (...sent: { row: ReturnType<typeof rowOf> }[]) => {
    const store = memorySigned();
    for (const each of sent) await store.put(CHAIN, each.row);
    return store;
};
/** A request's bytes, to ask with by hand. */
const PACKED = packRequest({ id: A1.id });

type Answers = (n: number) => Response | Promise<Response>;
/** A NODE THAT WRITES DOWN WHAT IT IS ASKED: where, with which token, and about which transaction. It answers bytes that say nothing, unless `answers` says otherwise. */
const node = (answers: Answers = () => new Response(Uint8Array.of(1, 2, 3), { status: 200 })) => {
    const calls: { url: string; token: string | null; id: string | undefined }[] = [];
    const send = (async (url: unknown, init?: RequestInit) => {
        calls.push({ url: String(url), token: new Headers(init?.headers).get("authorization"), id: readRequest(init?.body)?.id });
        return answers(calls.length - 1);
    }) as typeof fetch;
    return { calls, send };
};
/** An answer that comes when the test gives it. */
const later = () => {
    let give!: () => void;
    const answered = new Promise<Response>((resolve) => (give = () => resolve(new Response(Uint8Array.of(1, 2, 3), { status: 200 }))));
    return { answered, give };
};
const seen = (check: () => void) => vi.waitFor(check, { interval: 1 });

afterEach(async () => {
    setProofsPage(undefined);
    // (The context asks no more: nothing of one test runs into the next.)
    await askSoon();
});

describe("a /host.html document", () => {
    /** A DOCUMENT with `store`'s rows; `token`: the key store's answer (default: "token-of-<account>"). */
    const documentOf = (store: ReturnType<typeof memorySigned>, answers?: Answers, token?: (origin: string, account: string) => Promise<string | undefined>) => {
        const pages: EnteredPage[] = [];
        const net = node(answers);
        /** Each reading of a token: through which page's origin, and whose. */
        const tokens: { origin: string; account: string }[] = [];
        /** Each pass this document started of its own accord. */
        const passes: Promise<unknown>[] = [];
        let asks!: AskDeps;
        const entered = documentProofs(
            {
                pages: () => pages,
                chain: async () => CHAIN,
                store,
                token: (origin, account) => (tokens.push({ origin, account }), token ? token(origin, account) : Promise.resolve(`token-of-${account}`)),
                url: ADDRESS,
                send: net.send,
            },
            (given) => {
                asks = given;
                setProofsPage(given);
            },
            () => {
                const pass = askSoon();
                passes.push(pass);
                return pass;
            },
        );
        /** A page of the frame is entered as `account` (frame.ts `enter`). */
        const enter = (account: string, origin = HOME) => {
            const page: EnteredPage = { closed: false, host: {}, user: account, origin };
            pages.push(page);
            entered(account);
            return page;
        };
        return { pages, net, tokens, passes, asks, entered, enter, idle: () => Promise.all(passes) };
    };

    it("THE FIRST PAGE ENTERED AS AN ACCOUNT: that account's rows are asked about, newest first, at the address given, with that account's token; and nobody else's rows", async () => {
        const d = documentOf(await storeOf(A1, B1, A2));
        d.enter("alice");
        await d.idle();
        expect(d.net.calls).toStrictEqual([
            { url: ADDRESS, token: "Bearer token-of-alice", id: A2.id },
            { url: ADDRESS, token: "Bearer token-of-alice", id: A1.id },
        ]);
    });
    it("it starts ONE pass", async () => {
        const d = documentOf(await storeOf(A1));
        d.enter("alice");
        await d.idle();
        expect(d.passes).toHaveLength(1);
    });
    it("FURTHER CHANNELS ENTERED AS THE SAME ACCOUNT START NONE", async () => {
        const d = documentOf(await storeOf(A1));
        d.enter("alice");
        d.enter("alice");
        await d.idle();
        d.enter("alice");
        expect(d.passes).toHaveLength(1);
    });
    it("ANOTHER ACCOUNT IN FRONT STARTS ONE, asked as that account with its own token", async () => {
        const d = documentOf(await storeOf(A1, B1));
        const page = d.enter("alice");
        await d.idle();
        page.user = "bob";
        d.entered("bob");
        await d.idle();
        expect([d.passes.length, d.net.calls[1]]).toStrictEqual([2, { url: ADDRESS, token: "Bearer token-of-bob", id: B1.id }]);
    });
    it("and the account before in front again starts one more: it is another than the one the last was started for", async () => {
        const d = documentOf(await storeOf(A1, B1));
        const page = d.enter("alice");
        for (const account of ["bob", "alice"]) {
            page.user = account;
            d.entered(account);
        }
        await d.idle();
        expect(d.passes).toHaveLength(3);
    });
    it.each([
        ["nobody", undefined],
        ["an empty name", ""],
    ])("A SIGN-OUT STARTS NONE: %s", async (_name, nobody) => {
        const d = documentOf(await storeOf(A1));
        const page = d.enter("alice");
        await d.idle();
        page.user = nobody;
        d.entered(nobody);
        expect(d.passes).toHaveLength(1);
    });
    it("the same account in again after a sign-out starts none either: the last pass was started for it", async () => {
        const d = documentOf(await storeOf(A1));
        const page = d.enter("alice");
        page.user = undefined;
        d.entered(undefined);
        page.user = "alice";
        d.entered("alice");
        await d.idle();
        expect(d.passes).toHaveLength(1);
    });

    describe("who the passes ask as", () => {
        it("the account a page was last entered as", async () => {
            const d = documentOf(await storeOf(A1));
            d.enter("alice");
            d.enter("bob");
            expect(await d.asks.account()).toBe("bob");
        });
        it.each([
            ["is entered as nobody now (a sign-out)", (page: EnteredPage) => void (page.user = undefined)],
            ["is entered as another account now", (page: EnteredPage) => void (page.user = "carol")],
            ["is closed", (page: EnteredPage) => void (page.closed = true)],
            ["is on no host (it is being entered again)", (page: EnteredPage) => void (page.host = undefined)],
        ])("nobody, when the one page that was entered as it %s", async (_name, change) => {
            const d = documentOf(await storeOf(A1));
            change(d.enter("alice"));
            expect(await d.asks.account()).toBeUndefined();
        });
        it("still that account while another page of the frame is entered as it", async () => {
            const d = documentOf(await storeOf(A1));
            d.enter("alice").closed = true;
            d.enter("alice");
            expect(await d.asks.account()).toBe("alice");
        });
    });

    describe("the token", () => {
        it("is read through a page that is open and entered as the account, once for each request, when it is sent", async () => {
            const d = documentOf(await storeOf(A1, A2));
            d.enter("alice", "https://gone.net.example").closed = true;
            d.enter("bob", "https://other.net.example");
            d.enter("alice", HOME);
            await d.idle();
            expect(d.tokens).toStrictEqual([
                { origin: HOME, account: "alice" },
                { origin: HOME, account: "alice" },
            ]);
        });
        it("with no page entered as the account, the session is refused", async () => {
            const d = documentOf(await storeOf(A1));
            d.enter("alice").user = undefined;
            expect(await d.asks.ask(PACKED, "alice")).toStrictEqual({ failed: "session" });
        });
        it("and then no token is read and nothing is sent", async () => {
            const d = documentOf(await storeOf(A1));
            d.enter("alice").user = undefined;
            await d.idle();
            await d.asks.ask(PACKED, "alice");
            expect([d.tokens, d.net.calls]).toStrictEqual([[], []]);
        });
        it.each([
            ["the key store has none", async () => undefined],
            [
                "the key store cannot be read",
                async () => {
                    throw new Error("locked");
                },
            ],
        ])("%s: the session is refused", async (_name, token) => {
            const d = documentOf(await storeOf(), undefined, token);
            d.enter("alice");
            await expect(d.asks.ask(PACKED, "alice")).resolves.toStrictEqual({ failed: "session" });
        });
        it("the key store has none: nothing is sent", async () => {
            const d = documentOf(await storeOf(), undefined, async () => undefined);
            d.enter("alice");
            await d.asks.ask(PACKED, "alice");
            expect(d.net.calls).toStrictEqual([]);
        });
    });

    describe("A PASS UNDER WAY STOPS BEFORE ITS NEXT REQUEST", () => {
        /** alice's three rows are being asked about, and the node has not answered the first request yet. */
        const underWay = async () => {
            const first = later();
            const d = documentOf(await storeOf(A1, A2, A3), (n) => (n === 0 ? first.answered : new Response(Uint8Array.of(1, 2, 3), { status: 200 })));
            const page = d.enter("alice");
            await seen(() => expect(d.net.calls.length).toBeGreaterThan(0));
            return { d, page, first };
        };
        it("(with nothing changed it asks about all three)", async () => {
            const { d, first } = await underWay();
            first.give();
            await d.idle();
            expect(d.net.calls.map((call) => call.id)).toStrictEqual([A3.id, A2.id, A1.id]);
        });
        it("when the account signs out meanwhile", async () => {
            const { d, page, first } = await underWay();
            page.user = undefined;
            d.entered(undefined);
            first.give();
            await d.idle();
            expect(d.net.calls.map((call) => call.id)).toStrictEqual([A3.id]);
        });
        it("when another account comes in front meanwhile: its own pass follows, as that account", async () => {
            const { d, page, first } = await underWay();
            await d.asks.store.put(CHAIN, B1.row);
            page.user = "bob";
            d.entered("bob");
            first.give();
            await d.idle();
            expect(d.net.calls).toStrictEqual([
                { url: ADDRESS, token: "Bearer token-of-alice", id: A3.id },
                { url: ADDRESS, token: "Bearer token-of-bob", id: B1.id },
            ]);
        });
    });
});

describe("a host's worker", () => {
    const workerOf = (user: string, token: () => string | undefined, answers?: Answers) => {
        const net = node(answers);
        return { net, asks: (store: ReturnType<typeof memorySigned>) => workerProofs({ user, chain: CHAIN, store, token, url: ADDRESS, send: net.send }) };
    };
    it("asks as its user, about its user's rows, at the address given, with the user's token AS IT IS WHEN EACH REQUEST IS SENT", async () => {
        const first = later();
        let token = "first-token";
        const w = workerOf("alice", () => token, (n) => (n === 0 ? first.answered : new Response(Uint8Array.of(1, 2, 3), { status: 200 })));
        setProofsPage(w.asks(await storeOf(A1, B1, A2)));
        const pass = askSoon();
        await seen(() => expect(w.net.calls.length).toBeGreaterThan(0));
        token = "second-token";
        first.give();
        await pass;
        expect(w.net.calls).toStrictEqual([
            { url: ADDRESS, token: "Bearer first-token", id: A2.id },
            { url: ADDRESS, token: "Bearer second-token", id: A1.id },
        ]);
    });
    it("its chain is the one it was made for", async () => {
        expect(await workerOf("alice", () => "t").asks(memorySigned()).chain()).toBe(CHAIN);
    });
    it("A GUEST'S WORKER: nobody is signed in", async () => {
        expect(await workerOf("", () => "the-guests-token").asks(memorySigned()).account()).toBeUndefined();
    });
    it.each([
        ["a guest's worker, asked as nobody", "", ""],
        ["a user's worker, asked as another account", "alice", "bob"],
    ])("%s: the session is refused", async (_name, user, as) => {
        expect(await workerOf(user, () => "a-token").asks(memorySigned()).ask(PACKED, as)).toStrictEqual({ failed: "session" });
    });
    it.each([
        ["a guest's worker, asked as nobody", "", ""],
        ["a user's worker, asked as another account", "alice", "bob"],
    ])("%s: nothing is sent, and so no token", async (_name, user, as) => {
        const w = workerOf(user, () => "a-token");
        await w.asks(memorySigned()).ask(PACKED, as);
        expect(w.net.calls).toStrictEqual([]);
    });
});
