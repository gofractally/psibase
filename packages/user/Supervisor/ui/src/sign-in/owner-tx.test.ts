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

import { accountName } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import type { Tapos as Header } from "../../../../CommonApi/common/packages/common-lib/src/tapos";
import { readSigningHead, signatureBudget, signedPreimage } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { fromHex, toHex } from "../host/host";
import { accountNumber, claimsOf, packSignedTransaction, packTransaction, signedOf, taposOf } from "../host/transaction";
import { pushAsOwnerToBlock, pushSignedToBlock } from "./owner-tx";

// (The log of what this origin sent is not what is looked at here.)
vi.mock("../host/signed-log", () => ({ noteSending: () => undefined, noteResponse: () => undefined }));

// THE HEADER'S MAKER, with one way in for a test: `made.header` is handed each header the library makes for a
// signing and gives the one the page gets (not set: as it is). Everything else of the module is the library's own.
type Sequenced = Header & { sequence: number };
const made = vi.hoisted(() => ({ header: undefined as undefined | ((header: Sequenced) => Sequenced) }));
vi.mock("../../../../CommonApi/common/packages/common-lib/src/tapos", async (original) => {
    const library = await original<typeof import("../../../../CommonApi/common/packages/common-lib/src/tapos")>();
    return { ...library, sequencedTapos: (...given: Parameters<typeof library.sequencedTapos>): Sequenced => (made.header ?? ((header: Sequenced) => header))(library.sequencedTapos(...given)) };
});

const VECTORS = resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors");
const PACKED_HEAD = fromHex((JSON.parse(readFileSync(resolve(VECTORS, "signed-transaction.json"), "utf8")) as { signingHead: { packed: string }[] }).signingHead[0].packed);
const HEAD = readSigningHead(PACKED_HEAD);
/** What a key signs for a packed `Transaction` built for that head. */
const signsFor = (packed: Uint8Array) => toHex(sha256(signedPreimage(HEAD.refBlockId, sha256(packed))));
const NET = { siblingOrigin: (service: string) => `https://${service}.net.example`, token: "a-token" };
// A secp256k1 key as the chain stores it (hex DER), and what the key answers.
const KEY = "3036301006072a8648ce3d020106052b8104000a0322000279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";
// Another one: the key an account's devices sign with, where its owner key is the one above.
const ACTIVE_KEY = "3036301006072a8648ce3d020106052b8104000a03220002c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5";
const PROOF = "ab".repeat(64);
/** The packed arguments the auth service answers for an action. */
const ARGUMENTS = Uint8Array.of(1, 2, 3);
const IN_BLOCK = () => new Response(JSON.stringify({ outcome: "ok", level: "block" }), { status: 200 });
/** The node's answer to a push it refused in its trial, with these words. */
const refused = (error: string) => () => new Response(JSON.stringify({ outcome: "failed", level: "none", error }), { status: 200 });

/**
 * The node and the key. `pushes`: the node's answers to the pushes, in order (after them: in a block). `checker`:
 * what the account's record answered beside the key that signs (not given: the usual checker of such a key). `key`:
 * that key as the record has it (not given: `KEY`). `proof`: what the key answers (not given: `PROOF`). `events`:
 * every request and every question to the key, in the order they happened; `pushed`: the bytes of each push;
 * `packed`: the `Transaction` in each, read back with this host's own reader.
 */
const world = (o: { pushes?: (() => Response)[]; checker?: unknown; key?: string; proof?: string } = {}) => {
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
        // (The account's last sequence, asked after a refusal for its sequence.)
        if (at === "/graphql") return new Response(JSON.stringify({ data: { getAccount: { txSequence: Number(HEAD.headTime) + 4 } } }));
        throw new Error(`the node was asked ${at}`);
    });
    const signer = { checker: "checker" in o ? o.checker : "verify-k1", claimHex: o.key ?? KEY, sign: (digest: Uint8Array) => (events.push(`sign ${toHex(digest)}`), o.proof ?? PROOF) };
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
        const keys = { owner: { key: KEY, seq: "0" }, active: { key: ACTIVE_KEY, seq: "0" }, signAsOwner: async (digest: Uint8Array) => (events.push(`sign ${toHex(digest)}`), PROOF) };
        return ended(pushAsOwnerToBlock(NET, account, keys, record, [{ method: "setActive", data: {} }]));
    };
    /** The claims of each transaction that was pushed: the checker's 8 bytes as a number, and the key. */
    const claims = () => packed.map((one) => claimsOf(one).map((c) => [c.service, toHex(c.data)]));
    return { events, pushed, packed, push, asOwner, claims };
};

afterEach(() => {
    vi.unstubAllGlobals();
    made.header = undefined;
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
            [{ sender: "karl", service: "auth-sig", method: "setActive", data: ARGUMENTS }],
            { expiration: HEAD.headTime, flags: 2, refBlockIndex: HEAD.refBlockIndex, claimBudget: signatureBudget(HEAD.claimGasLimit, HEAD.claimGasSetup, 1)! },
            [{ service: accountNumber("verify-k1")!, data: fromHex(KEY) }],
        );
        expect(w.pushed.map(toHex)).toEqual([toHex(packSignedTransaction(transaction, [fromHex(PROOF)]))]);
    });

    it("ITS HEADER IS FOR THAT HEAD: sequenced from the head's time, the head's block, and the budget for its one signature", async () => {
        const w = world();
        await w.push("bob");
        expect(taposOf(w.packed[0])).toEqual({ expiration: HEAD.headTime, flags: 2, refBlockIndex: HEAD.refBlockIndex, claimBudget: signatureBudget(HEAD.claimGasLimit, HEAD.claimGasSetup, 1) });
    });

    it("A TRANSACTION WHOSE HEADER NAMES ANOTHER BLOCK THAN THE HEAD'S IS NOT SIGNED: read back from the bytes this page packed, the key is not asked and nothing is pushed", async () => {
        // (A header made for the block after the head's: what the page packs of it does not name the block it would be signed for.)
        made.header = (header) => ({ ...header, refBlockIndex: header.refBlockIndex + 1 });
        const w = world();
        expect([await w.push("carol"), w.events.filter((e) => e.startsWith("sign") || e.endsWith("/push_transaction"))]).toEqual(["the transaction's header does not name the block it would be signed for", []]);
    });

    it("REFUSED FOR ITS SEQUENCE, IT IS SIGNED AGAIN ONCE, AS A NEW SIGNING: the head is read anew, and the key is handed the hash for the transaction built then", async () => {
        const w = world({ pushes: [refused("sequence 1800000000 is not above the last of dave")] });
        expect([await w.push("dave"), w.events.filter((e) => e.endsWith("/head") || e.startsWith("sign"))]).toEqual([
            "done",
            ["GET /common/tapos/head", `sign ${signsFor(w.packed[0])}`, "GET /common/tapos/head", `sign ${signsFor(w.packed[1])}`],
        ]);
        // (The second is another transaction: its sequence is above the chain's last, which the node said was 4 above the head's time.)
        expect(w.packed.map((one) => taposOf(one).expiration)).toEqual([HEAD.headTime, HEAD.headTime + 5n]);
    });

    it("AFTER THE REFUSAL THAT NAMES A BLOCK NOTHING SIGNS AGAIN BY ITSELF: one head, one signature, one push, and the person reads the node's words", async () => {
        const w = world({ pushes: [refused("the transaction names a block this chain does not hold")] });
        expect([await w.push("erin"), w.events.filter((e) => e.endsWith("/head") || e.startsWith("sign") || e.endsWith("/push_transaction")).length]).toEqual(["the transaction names a block this chain does not hold", 3]);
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
        const w = world({ checker: "verify-sig" });
        expect([await w.push("frank"), w.claims()]).toEqual(["done", [[[accountNumber("verify-sig"), KEY]]]]);
    });

    it("THE OWNER KEY IN THE VAULT: the claim carries the checker the record answered beside the owner key, where that is not the usual one", async () => {
        const w = world();
        expect([await w.asOwner("gina", { owner: "verify-sig", active: "verify-sig" }), w.claims()]).toEqual(["done", [[[accountNumber("verify-sig"), KEY]]]]);
    });

    it("THE OWNER'S TRANSACTION IS SIGNED FOR THE OWNER KEY'S PAIR, not the signing key's, where the two differ: the owner key, and the checker beside IT", async () => {
        const w = world();
        expect([await w.asOwner("henry", { owner: "verify-k1", active: "verify-sig" }), w.claims()]).toEqual(["done", [[[accountNumber("verify-k1"), KEY]]]]);
    });

    it("A RECORD THAT GIVES NO CHECKER BESIDE THE KEY: the person reads that the key could not be read; the node is asked nothing, the key signs nothing, nothing is pushed", async () => {
        for (const checker of [undefined, null, "", 7, "Not A Name"]) {
            const w = world({ checker });
            expect([await w.push("irene"), w.events], String(checker)).toEqual(["The key of irene could not be read. Nothing was signed.", []]);
            const o = world();
            expect([await o.asOwner("irene", { owner: checker, active: "verify-k1" }), o.events], String(checker)).toEqual(["The key of irene could not be read. Nothing was signed.", []]);
        }
    });

    it("THE CLAIM'S 8 BYTES ARE THE CHECKER'S AS THEY ARE, never by way of a name: a checker account whose number is not the code of its spelling is carried whole", async () => {
        // The vector file's first account whose NUMBER DOES NOT SPELL ITS NAME BACK (its name is hashed into it): the
        // text of that number is not the name, and no literal name's number. (doc/consensus/vectors/account-names.json; read, not copied.)
        const row = (JSON.parse(readFileSync(resolve(VECTORS, "account-names.json"), "utf8")) as { names: { name: string; number: string; hashed: boolean; text: string }[] }).names.find((n) => n.hashed && !n.name.includes("+"))!;
        // (Its name gives the number; the number's text is not that name, and read as a name it gives no number at all.)
        expect([accountNumber(row.name), accountName(BigInt(row.number)), accountNumber(row.text)]).toEqual([BigInt(row.number), row.text, undefined]);
        const w = world({ checker: row.name });
        expect([await w.push("oscar"), w.claims()]).toEqual(["done", [[[BigInt(row.number), KEY]]]]);
    });
});
