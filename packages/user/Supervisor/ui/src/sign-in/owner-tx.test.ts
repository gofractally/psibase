// A transaction a sign-in page signs with an account's own key (owner-tx.ts), in the order of doc/consensus/claims.md,
// section 8: the chain's head, read once for one signing and as the node packs it; the transaction built for that
// head; the key handed the hash for the head's block and the transaction's id; the push.
//
// THE PAGE PACKS THE TRANSACTION ITSELF (the shared library's module, common-lib transaction-bytes.ts): the node
// packs an action's arguments and nothing else. What the page pushed is read back here by ANOTHER packer, this
// host's own (host/transaction.ts: psio's records, held to the same vector file).
//
// The node is stood in for by `fetch`: its head is the vector file's (doc/consensus/vectors/signed-transaction.json;
// read, not copied). NO NODE SERVES THIS HEAD YET: nothing here is a walk.
import { sha256 } from "@noble/hashes/sha256";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";

import { signatureBudget, signedPreimage } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { readSigningHead } from "@psibase/common-lib/tapos";
import { fromHex, toHex } from "../host/host";
import { claimsOf, packSignedTransaction, packTransaction, signedOf, taposOf } from "../host/transaction";
import { named } from "../test/named";
import { pushAsOwnerToBlock, pushSignedToBlock } from "./owner-tx";

// (The log of what this origin sent is not what is looked at here.)
vi.mock("../host/signed-log", () => ({ noteSending: () => undefined, noteResponse: () => undefined }));

// THE HEADER'S MAKER AND THE HEAD'S READER, each with one way in for a test. `made.header` is handed each header this
// package's one maker of it makes for a signing (../hash-header.ts) and gives the one the page gets; `made.head` is
// handed each head the library read from the node and gives the one the page gets (not set: as it is). Everything
// else of the two modules is their own.
type Header = ReturnType<typeof import("../hash-header").hashHeader>;
type Head = Awaited<ReturnType<typeof import("@psibase/common-lib/tapos").fetchHead>>;
const made = vi.hoisted(() => ({ header: undefined as undefined | ((header: Header) => Header), head: undefined as undefined | ((head: Head) => Head) }));
vi.mock("@psibase/common-lib/tapos", async (original) => {
    const library = await original<typeof import("@psibase/common-lib/tapos")>();
    return {
        ...library,
        fetchHead: async (...given: Parameters<typeof library.fetchHead>): Promise<Head> => (made.head ?? ((head: Head) => head))(await library.fetchHead(...given)),
    };
});
vi.mock("../hash-header", async (original) => {
    const own = await original<typeof import("../hash-header")>();
    return { ...own, hashHeader: (...given: Parameters<typeof own.hashHeader>): Header => (made.header ?? ((header: Header) => header))(own.hashHeader(...given)) };
});

const VECTORS = resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors");
const SIGNED = JSON.parse(readFileSync(resolve(VECTORS, "signed-transaction.json"), "utf8")) as { signingHead: { packed: string }[]; claim: { name: string; verifier: string }[] };
const PACKED_HEAD = fromHex(SIGNED.signingHead[0].packed);
const HEAD = readSigningHead(PACKED_HEAD);
/**
 * Two hashes of checker code as an account's record answers them beside a key, all 32 bytes, in order: verify-k1's
 * and verify-r1's of the vector file's list of the three default checkers (checkers.json; read, not copied).
 */
const DEFAULTS = (JSON.parse(readFileSync(resolve(VECTORS, "checkers.json"), "utf8")) as { cases: { name: string; entries: { codeHash: string }[] }[] }).cases.find(
    (c) => c.name === "the default checker of each key type (verify-k1, verify-r1, verify-384) with the three hashes",
)!;
const [K1, P256] = DEFAULTS.entries.map((entry) => fromHex(entry.codeHash));
/** What a key signs for a packed `Transaction` built for that head (none packed: said so, and no hash). */
const signsFor = (packed: Uint8Array | undefined) => (packed ? toHex(sha256(signedPreimage(HEAD.refBlockId, sha256(packed)))) : "no transaction was packed");
const NET = { siblingOrigin: (service: string) => `https://${service}.net.example`, token: "a-token" };
// A secp256k1 key as the chain stores it (hex DER), and what the key answers.
const KEY = "3036301006072a8648ce3d020106052b8104000a0322000279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";
// Another one: the key an account's devices sign with, where its owner key is the one above.
const ACTIVE_KEY = "3036301006072a8648ce3d020106052b8104000a03220002c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5";
const PROOF = "ab".repeat(64);
/** The packed arguments the auth service answers for an action. */
const ARGUMENTS = Uint8Array.of(1, 2, 3);
const IN_BLOCK = () => new Response(JSON.stringify({ outcome: "ok", level: "block" }), { status: 200 });
/**
 * The node's answer to a push whose trial failed, with these words (packages/system/Transact/PUSH-LEVELS.md: status
 * 200 and the outcome `trial_failed` at the level `speculative`). Of its members the page reads `error`, and
 * `refusal` where the answer has one: this one has none.
 */
const refused = (error: string) => () => new Response(JSON.stringify({ outcome: "trial_failed", level: "speculative", error }), { status: 200 });
/**
 * THE NODE'S OTHER ROADS FOR A REFUSAL (packages/system/Transact/PUSH-LEVELS.md), each with the words given.
 * `atOnce`: status 500 and the words as text (the push is refused in the node's first look, before anything of it is
 * kept, and no object is built). `atOnceObject`: the same look answered with the refusal object, a service its cause,
 * with no id and no action. `inBlock`: status 200 and the outcome `failed` at the level `block` (the trial passed, and
 * the transaction failed where the node applied it: it is in no block).
 */
const atOnce = (words: string) => () => new Response(`${words}\n`, { status: 500 });
const atOnceObject = (words: string) => () =>
    new Response(JSON.stringify({ cause: "service", error: { trxId: "", actionIndex: null, service: null, method: null, bytes: toHex(new TextEncoder().encode(words)) }, text: words }), { status: 500 });
const inBlock = (words: string) => () => new Response(JSON.stringify({ outcome: "failed", level: "block", error: words }), { status: 200 });
/** The chain's two refusals of a transaction for its time alone (Transact, where it checks the header), in its words. */
const EXPIRED = "transaction has expired";
const TOO_EARLY = "transaction was submitted too early: it may expire at most 10 seconds after the block's time";
/** A chain that goes on: each head the page is given is three seconds after the one before it (the first: the vector file's). */
const goesOn = () => {
    let reads = 0;
    made.head = (head) => ({ ...head, headTime: head.headTime + 3n * BigInt(reads++) });
};
/** What the page's asker of the vault throws where the vault no longer holds what the passkey unlocked: the vault's words. */
const NOT_HELD = "The passkey has to be used again.";

/**
 * The node and the key. `pushes`: the node's answers to the pushes, in order (after them: in a block); one that
 * throws is a push whose answer never came. `checker`:
 * what the account's record answered beside the key that signs (not given: the usual checker of such a key). `key`:
 * that key as the record has it (not given: `KEY`). `proof`: what the key answers (not given: `PROOF`). `heldFor`:
 * for how many signings the vault holds the owner key (not given: for all); asked after them, it throws `NOT_HELD`.
 * `events`: every request and every question to the key, in the order they happened; `pushed`: the bytes of each push;
 * `packed`: the `Transaction` in each, read back with this host's own reader. `steps`: the events of the signings
 * alone (each head read, each question to the key, each push), a question to the key said as `sign`.
 */
const world = (o: { pushes?: (() => Response)[]; checker?: unknown; key?: string; proof?: string; heldFor?: number } = {}) => {
    const events: string[] = [];
    const pushed: Uint8Array[] = [];
    const packed: Uint8Array[] = [];
    const pushes = [...(o.pushes ?? [])];
    vi.stubGlobal("fetch", async (input: RequestInfo | URL, init?: RequestInit) => {
        const at = new URL(String(input), "https://supervisor.net.example").pathname;
        events.push(`${init?.method ?? "GET"} ${at}`);
        const answered = (bytes: Uint8Array) => new Response(bytes as BodyInit, { status: 200 });
        if (at === "/common/tapos/head") return answered(PACKED_HEAD);
        if (at.startsWith("/pack_action/")) return answered(ARGUMENTS);
        // (A node that packs whatever it is asked to: a page that asked would not be stopped by its answer.)
        if (at.startsWith("/common/pack/")) return answered(Uint8Array.of());
        if (at === "/push_transaction") {
            pushed.push(new Uint8Array(await (init!.body as Blob).arrayBuffer()));
            packed.push(signedOf(pushed[pushed.length - 1]).transaction);
            return (pushes.shift() ?? IN_BLOCK)();
        }
        // (Nothing else is answered: a request for anything else fails as a request, and stays in `events`.)
        throw new Error(`the node was asked ${at}`);
    });
    const signer = { checker: "checker" in o ? o.checker : K1, claimHex: o.key ?? KEY, sign: (digest: Uint8Array) => (events.push(`sign ${toHex(digest)}`), o.proof ?? PROOF) };
    const ended = (sent: Promise<void>) =>
        sent.then(
            () => "done",
            (e: Error) => e.message,
        );
    /** How the push ended: "done", or the words it failed with. */
    const push = (account: string, method = "setActive") => ended(pushSignedToBlock(NET, account, signer, [{ method, data: {} }]));
    /** The same with the account's owner key, which signs in the vault: `stored` is what the account's record answered beside its two keys. */
    const asOwner = (account: string, stored: { owner: unknown; active: unknown }) => {
        // (The record of both keys, as the pages hand it over.)
        const record = { owner: { key: KEY, seq: 0n, checker: stored.owner }, active: { key: ACTIVE_KEY, seq: 0n, checker: stored.active } };
        let asked = 0;
        const signAsOwner = async (digest: Uint8Array) => {
            events.push(`sign ${toHex(digest)}`);
            if (asked++ >= (o.heldFor ?? Infinity)) throw new Error(NOT_HELD);
            return PROOF;
        };
        const keys = { owner: { key: KEY, seq: "0" }, active: { key: ACTIVE_KEY, seq: "0" }, signAsOwner };
        return ended(pushAsOwnerToBlock(NET, account, keys, record, [{ method: "setActive", data: {} }]));
    };
    /** The claims of each transaction that was pushed: the hash that names the checker's code, all of it, and the key. */
    const claims = () => packed.map((one) => claimsOf(one).map((c) => [toHex(c.verifier), toHex(c.data)]));
    const steps = () => events.filter((e) => !e.includes("/pack_action/")).map((e) => (e.startsWith("sign ") ? "sign" : e));
    return { events, pushed, packed, push, asOwner, claims, steps };
};

afterEach(() => {
    vi.unstubAllGlobals();
    made.header = undefined;
    made.head = undefined;
});

describe("a transaction signed with an account's own key, from a sign-in page", () => {
    it("THE ORDER: the head is read; the transaction is packed for it; the key is handed the hash for the head's block and that transaction's id (not the bare id); the push", async () => {
        const w = world();
        expect([await w.push("alice"), w.events]).toEqual(["done", ["POST /pack_action/setActive", "GET /common/tapos/head", `sign ${signsFor(w.packed[0])}`, "POST /push_transaction"]]);
    });

    it("THE NODE PACKS NOTHING OF THE TRANSACTION: it is asked for the action's packed arguments, the head and the push, and for nothing at /common/pack/", async () => {
        const w = world();
        await w.push("judy");
        expect([w.events.filter((e) => e.includes("/common/pack/")), w.events.filter((e) => !e.startsWith("sign"))]).toEqual([[], ["POST /pack_action/setActive", "GET /common/tapos/head", "POST /push_transaction"]]);
    });

    it("WHAT IS PUSHED IS THE TRANSACTION FOR THAT HEAD AND ITS ONE PROOF, byte for byte what another packer makes of the same members", async () => {
        const w = world();
        await w.push("karl");
        const transaction = packTransaction(
            named([{ sender: "karl", service: "auth-sig", method: "setActive", data: ARGUMENTS }]),
            { expiration: HEAD.headTime + 8n, flags: 0, refBlockIndex: HEAD.refBlockIndex, claimBudget: signatureBudget(HEAD.claimGasLimit, HEAD.claimGasSetup, 1)! },
            [{ verifier: K1, data: fromHex(KEY) }],
        );
        expect(w.pushed.map(toHex)).toEqual([toHex(packSignedTransaction(transaction, [fromHex(PROOF)]))]);
    });

    it("ITS HEADER IS FOR THAT HEAD, AND IT IS NOT SEQUENCED: no flag, good until eight seconds after the head's time, the head's block, and the budget for its one signature", async () => {
        const w = world();
        await w.push("bob");
        expect(taposOf(w.packed[0])).toEqual({ expiration: HEAD.headTime + 8n, flags: 0, refBlockIndex: HEAD.refBlockIndex, claimBudget: signatureBudget(HEAD.claimGasLimit, HEAD.claimGasSetup, 1) });
    });

    it("WHERE THE CHAIN'S LIMIT GIVES NO BUDGET FOR ONE SIGNATURE NOTHING IS SIGNED AND NOTHING IS PUSHED: the person reads the library's sentence, and no budget of 0 stands in its place", async () => {
        // (A limit under what one proof needs with the setup, as the library's own case of it has.)
        made.head = (head) => ({ ...head, claimGasLimit: 10_000_000n });
        const w = world();
        expect([await w.push("gus"), w.steps()]).toEqual(["the chain's limit for proofs does not cover one signature", ["GET /common/tapos/head"]]);
    });

    it("A TRANSACTION WHOSE HEADER NAMES ANOTHER BLOCK THAN THE HEAD'S IS NOT SIGNED: read back from the bytes this page packed, the key is not asked and nothing is pushed", async () => {
        // (A header made for the block after the head's: what the page packs of it does not name the block it would be signed for.)
        made.header = (header) => ({ ...header, refBlockIndex: header.refBlockIndex + 1 });
        const w = world();
        expect([await w.push("carol"), w.events.filter((e) => e.startsWith("sign") || e.endsWith("/push_transaction"))]).toEqual(["the transaction's header does not name the block it would be signed for", []]);
    });

    it.each([
        ["its time has passed, said in words in the node's first look", atOnce(EXPIRED)],
        ["its time has passed, said in the refusal object", atOnceObject(EXPIRED)],
        ["its time has passed where the node applied it in a block", inBlock(EXPIRED)],
        ["its time lies too far ahead", atOnce(TOO_EARLY)],
    ])("REFUSED FOR ITS TIME ALONE (%s), IT IS SIGNED ONCE MORE, AS A NEW SIGNING: the head is read anew, the key is handed the hash for the transaction built then, and that one is taken", async (_how, refusal) => {
        goesOn();
        const w = world({ pushes: [refusal] });
        // (The second is another transaction, for the head read then: its time is counted from that head's.)
        expect([await w.push("dave"), w.events.filter((e) => !e.includes("/pack_action/")), w.packed.map((one) => taposOf(one).expiration)]).toEqual([
            "done",
            ["GET /common/tapos/head", `sign ${signsFor(w.packed[0])}`, "POST /push_transaction", "GET /common/tapos/head", `sign ${signsFor(w.packed[1])}`, "POST /push_transaction"],
            [HEAD.headTime + 8n, HEAD.headTime + 3n + 8n],
        ]);
    });

    it.each([
        ["its time has passed, both times", atOnce(EXPIRED), atOnceObject(EXPIRED)],
        ["its time lies too far ahead, both times", atOnce(TOO_EARLY), atOnce(TOO_EARLY)],
        ["its time has passed, then lies too far ahead", atOnce(EXPIRED), atOnce(TOO_EARLY)],
        ["its time lies too far ahead, then has passed", atOnce(TOO_EARLY), atOnce(EXPIRED)],
    ])("REFUSED FOR ITS TIME TWICE (%s), THE PERSON READS ONE SENTENCE AND NOTHING IS SIGNED A THIRD TIME: two heads, two signatures, two pushes, and not the node's words", async (_how, first, second) => {
        goesOn();
        // (A node that would refuse a third for its time as well.)
        const w = world({ pushes: [first, second, atOnce(EXPIRED)] });
        expect([await w.push("dave"), w.steps()]).toEqual([
            "The network turned this down twice because of its timing. Try again.",
            ["GET /common/tapos/head", "sign", "POST /push_transaction", "GET /common/tapos/head", "sign", "POST /push_transaction"],
        ]);
    });

    it("THE OWNER KEY IN THE VAULT, REFUSED FOR ITS TIME, AND THE VAULT NO LONGER HOLDS THE KEY AT THE SECOND SIGNING: the person reads the vault's sentence, and nothing is pushed a second time", async () => {
        goesOn();
        const w = world({ pushes: [atOnce(EXPIRED)], heldFor: 1 });
        expect([await w.asOwner("ivan", { owner: K1, active: K1 }), w.steps()]).toEqual([NOT_HELD, ["GET /common/tapos/head", "sign", "POST /push_transaction", "GET /common/tapos/head", "sign"]]);
    });

    it("NOTHING IS ASKED OF THE NODE BUT THE ACTION'S ARGUMENTS, THE HEAD AND THE PUSH, also where a push is refused for its time: no account's sequence is read", async () => {
        goesOn();
        const w = world({ pushes: [atOnce(EXPIRED)] });
        await w.push("hana");
        expect(w.events.filter((e) => !e.startsWith("sign "))).toEqual(["POST /pack_action/setActive", "GET /common/tapos/head", "POST /push_transaction", "GET /common/tapos/head", "POST /push_transaction"]);
    });

    // (The words of a used sequence, as the node refuses a sequenced transaction: this page's is not sequenced, and the words are as any other's.)
    const USED = "transaction sequence 1800000000 is not above the last of erin, 1800000000: this or a later transaction of the account was applied";
    it.each([
        ["one that names a block", refused("the transaction names a block this chain does not hold"), "the transaction names a block this chain does not hold"],
        ["one in the words of a used sequence", atOnceObject(USED), USED],
        [
            "the outcome `expired`, which the node says in words of its own",
            () => new Response(JSON.stringify({ outcome: "expired", level: "block", error: "The transaction expired before it was in a block." }), { status: 200 }),
            "The transaction expired before it was in a block.",
        ],
        [
            "no refusal: the node stopped waiting, and what became of the transaction is not known",
            () => new Response(JSON.stringify({ outcome: "wait_ended", error: "the node is stopping" }), { status: 503 }),
            "The node stopped waiting before the transaction was in a block. It is not known whether it was applied. Check, then try again.",
        ],
    ])("AFTER ANY OTHER ANSWER THAN A REFUSAL FOR ITS TIME NOTHING SIGNS AGAIN BY ITSELF (%s): one head, one signature, one push, and the person reads what the node's answer says", async (_what, answer, words) => {
        const w = world({ pushes: [answer] });
        expect([await w.push("erin"), w.steps()]).toEqual([words, ["GET /common/tapos/head", "sign", "POST /push_transaction"]]);
    });

    it("A PUSH WHOSE ANSWER NEVER CAME IS NOT SIGNED AGAIN: one head, one signature, one push, and the person reads the request's own failure", async () => {
        const w = world({
            pushes: [
                () => {
                    throw new TypeError("Failed to fetch");
                },
            ],
        });
        expect([await w.push("fred"), w.steps()]).toEqual(["Failed to fetch", ["GET /common/tapos/head", "sign", "POST /push_transaction"]]);
    });

    it("A KEY OR A SIGNATURE THAT IS NOT WHOLE BYTES IN HEX IS NOT PACKED: for the key the node is asked nothing; for the signature nothing is pushed", async () => {
        for (const key of ["", KEY.slice(1), `${KEY.slice(0, -2)}zz`, `0x${KEY}`]) {
            const w = world({ key });
            expect([await w.push("lena"), w.events], key.slice(0, 6)).toEqual(["The key of lena could not be read. Nothing was signed.", []]);
        }
        for (const proof of ["", PROOF.slice(1), `${PROOF.slice(0, -2)}zz`]) {
            const w = world({ proof });
            expect([await w.push("mona"), w.events.filter((e) => e.endsWith("/push_transaction"))], proof.slice(-6)).toEqual(["The key of mona did not sign. Nothing was sent.", []]);
        }
    });

    it("A NAME THAT IS NO ACCOUNT'S, OR A METHOD THAT IS NONE: the node is asked nothing and nothing is signed", async () => {
        const w = world();
        expect([await w.push("Not A Name"), w.events]).toEqual(["Not A Name is not an account's name", []]);
        expect([await w.push("nick", ""), w.events]).toEqual(["Missing action method", []]);
    });
});

// A KEY AN AUTH SERVICE HAS STORED FOR THE ACCOUNT is claimed with the checker ITS RECORD holds beside that key
// (gofractally/psibase#3275): never a constant, never one worked out from the key's type.
describe("the claim's checker is the one the account's record holds beside the key", () => {
    it("A KEY THAT WAS TYPED IN: the claim carries the checker the record answered, where that is not the usual one of such a key", async () => {
        const w = world({ checker: P256 });
        expect([await w.push("frank"), w.claims()]).toEqual(["done", [[[toHex(P256), KEY]]]]);
    });

    it("THE OWNER KEY IN THE VAULT: the claim carries the checker the record answered beside the owner key, where that is not the usual one", async () => {
        const w = world();
        expect([await w.asOwner("gina", { owner: P256, active: P256 }), w.claims()]).toEqual(["done", [[[toHex(P256), KEY]]]]);
    });

    it("THE OWNER'S TRANSACTION IS SIGNED FOR THE OWNER KEY'S PAIR, not the signing key's, where the two differ: the owner key, and the checker beside IT", async () => {
        const w = world();
        expect([await w.asOwner("henry", { owner: K1, active: P256 }), w.claims()]).toEqual(["done", [[[toHex(K1), KEY]]]]);
    });

    it("A RECORD THAT GIVES NO CHECKER BESIDE THE KEY: the person reads that the key could not be read; the node is asked nothing, the key signs nothing, nothing is pushed", async () => {
        // (Nothing; what is not 32 bytes: the first eight of a hash, a hash one byte short, one byte more; 32 zero bytes, which
        // name no code; and AN ACCOUNT'S NAME or a hash as text: no hash is read from text.)
        for (const checker of [undefined, null, "", 7, "verify-sig", toHex(P256), P256.subarray(0, 8), P256.subarray(1), Uint8Array.of(...P256, 0), new Uint8Array(32)]) {
            const w = world({ checker });
            expect([await w.push("irene"), w.events], String(checker)).toEqual(["The key of irene could not be read. Nothing was signed.", []]);
            const o = world();
            expect([await o.asOwner("irene", { owner: checker, active: K1 }), o.events], String(checker)).toEqual(["The key of irene could not be read. Nothing was signed.", []]);
        }
    });

    it("WHAT THE CLAIM NAMES ITS CHECKER BY IS THE RECORD'S 32 BYTES AS THEY ARE, whole and in order: the vector file's hash whose first eight bytes are zero is carried as any other", async () => {
        // (The file's made-up hash of that name: eight zero bytes, then 24 bytes that count up. A reader of a part of it,
        // or of its bytes in another order, carries another hash.)
        const zeroFirst = SIGNED.claim.find((c) => c.name === "a hash whose first eight bytes are zero (made up): it names code as any other does")!.verifier;
        const w = world({ checker: fromHex(zeroFirst) });
        expect([await w.push("oscar"), w.claims()]).toEqual(["done", [[[zeroFirst, KEY]]]]);
        const o = world();
        expect([await o.asOwner("oscar", { owner: fromHex(zeroFirst), active: K1 }), o.claims()]).toEqual(["done", [[[zeroFirst, KEY]]]]);
    });
});
