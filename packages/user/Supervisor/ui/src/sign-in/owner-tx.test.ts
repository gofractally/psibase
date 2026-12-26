// A transaction a sign-in page signs with an account's own key (owner-tx.ts), in the order of doc/consensus/claims.md,
// section 8: the chain's head, read once for one signing and as the node packs it; the transaction built for that
// head; the key handed the hash for the head's block and the transaction's id; the push.
//
// The node is stood in for by `fetch`: its head is the vector file's (doc/consensus/vectors/signed-transaction.json;
// read, not copied), and its JSON packer is this host's own packer (host/transaction.ts, held to the same file).
// NO NODE SERVES THIS HEAD YET: nothing here is a walk.
import { sha256 } from "@noble/hashes/sha256";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";

import { readSigningHead, signatureBudget, signedPreimage } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { fromHex, toHex } from "../host/host";
import { type Tapos, accountNumber, claimsOf, packSignedTransaction, packTransaction, taposOf } from "../host/transaction";
import { pushAsOwnerToBlock, pushSignedToBlock } from "./owner-tx";

// (The log of what this origin sent is not what is looked at here.)
vi.mock("../host/signed-log", () => ({ noteSending: () => undefined, noteResponse: () => undefined }));

const PACKED_HEAD = fromHex(
    (JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as { signingHead: { packed: string }[] }).signingHead[0].packed,
);
const HEAD = readSigningHead(PACKED_HEAD);
/** What a key signs for a packed `Transaction` built for that head. */
const signsFor = (packed: Uint8Array) => toHex(sha256(signedPreimage(HEAD.refBlockId, sha256(packed))));
const NET = { siblingOrigin: (service: string) => `https://${service}.net.example`, token: "a-token" };
// A secp256k1 key as the chain stores it (hex DER), and what the key answers.
const KEY = "3036301006072a8648ce3d020106052b8104000a0322000279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";
// Another one: the key an account's devices sign with, where its owner key is the one above.
const ACTIVE_KEY = "3036301006072a8648ce3d020106052b8104000a03220002c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5";
const PROOF = "ab".repeat(64);
const IN_BLOCK = () => new Response(JSON.stringify({ outcome: "ok", level: "block" }), { status: 200 });
/** The node's answer to a push it refused in its trial, with these words. */
const refused = (error: string) => () => new Response(JSON.stringify({ outcome: "failed", level: "none", error }), { status: 200 });

type Asked = {
    tapos: { expiration: string; flags: number; refBlockIndex: number; claimBudget: number };
    actions: { sender: string; service: string; method: string; rawData: string }[];
    claims: { service: string; rawData: string }[];
};

/**
 * The node and the key. `packs`: what the node's packer makes of the header it is asked to pack (not given: as it
 * is). `pushes`: its answers to the pushes, in order (after them: in a block). `checker`: what the account's record
 * answered beside the key that signs (not given: the usual checker of such a key). `events`: every request and every
 * question to the key, in the order they happened; `packed`: each `Transaction` the node packed.
 */
const world = (o: { packs?: (tapos: Tapos) => Tapos; pushes?: (() => Response)[]; checker?: unknown } = {}) => {
    const events: string[] = [];
    const packed: Uint8Array[] = [];
    const pack = (t: Asked) =>
        packTransaction(
            t.actions.map((a) => ({ sender: a.sender, service: a.service, method: a.method, data: fromHex(a.rawData) })),
            (o.packs ?? ((tapos) => tapos))({ expiration: BigInt(Date.parse(t.tapos.expiration) / 1000), flags: t.tapos.flags, refBlockIndex: t.tapos.refBlockIndex, claimBudget: t.tapos.claimBudget }),
            t.claims.map((c) => ({ service: accountNumber(c.service)!, data: fromHex(c.rawData) })),
        );
    const pushes = [...(o.pushes ?? [])];
    vi.stubGlobal("fetch", async (input: RequestInfo | URL, init?: RequestInit) => {
        const at = new URL(String(input), "https://supervisor.net.example").pathname;
        events.push(`${init?.method ?? "GET"} ${at}`);
        const answered = (bytes: Uint8Array) => new Response(bytes as BodyInit, { status: 200 });
        if (at === "/common/tapos/head") return answered(PACKED_HEAD);
        if (at.startsWith("/pack_action/")) return answered(Uint8Array.of(1, 2, 3));
        if (at === "/common/pack/Transaction") {
            packed.push(pack(JSON.parse(String(init?.body)) as Asked));
            return answered(packed[packed.length - 1]);
        }
        if (at === "/common/pack/SignedTransaction") {
            const asked = JSON.parse(String(init?.body)) as { transaction: Asked; proofs: string[] };
            return answered(packSignedTransaction(pack(asked.transaction), asked.proofs.map(fromHex)));
        }
        if (at === "/push_transaction") return (pushes.shift() ?? IN_BLOCK)();
        // (The account's last sequence, asked after a refusal for its sequence.)
        if (at === "/graphql") return new Response(JSON.stringify({ data: { getAccount: { txSequence: Number(HEAD.headTime) + 4 } } }));
        throw new Error(`the node was asked ${at}`);
    });
    const signer = { checker: "checker" in o ? o.checker : "verify-k1", claimHex: KEY, sign: (digest: Uint8Array) => (events.push(`sign ${toHex(digest)}`), PROOF) };
    const ended = (pushed: Promise<void>) =>
        pushed.then(
            () => "done",
            (e: Error) => e.message,
        );
    /** How the push ended: "done", or the words it failed with. */
    const push = (account: string) => ended(pushSignedToBlock(NET, account, signer, [{ method: "setActive", data: {} }]));
    /** The same with the account's owner key, which signs in the vault: `stored` is what the account's record answered beside its two keys. */
    const asOwner = (account: string, stored: { owner: unknown; active: unknown }) => {
        // (The record of both keys, as the pages hand it over.)
        const record = { owner: { key: KEY, seq: 0n, checker: stored.owner }, active: { key: ACTIVE_KEY, seq: 0n, checker: stored.active } };
        const keys = { owner: { key: KEY, seq: "0" }, active: { key: ACTIVE_KEY, seq: "0" }, signAsOwner: async (digest: Uint8Array) => (events.push(`sign ${toHex(digest)}`), PROOF) };
        return ended(pushAsOwnerToBlock(NET, account, keys, record, [{ method: "setActive", data: {} }]));
    };
    /** The claims of each transaction the node packed: the checker's 8 bytes as a number, and the key. */
    const claims = () => packed.map((one) => claimsOf(one).map((c) => [c.service, toHex(c.data)]));
    return { events, packed, push, asOwner, claims };
};

describe("a transaction signed with an account's own key, from a sign-in page", () => {
    afterEach(() => vi.unstubAllGlobals());

    it("THE ORDER: the head is read; the transaction is packed for it; the key is handed the hash for the head's block and that transaction's id (not the bare id); the push", async () => {
        const w = world();
        expect([await w.push("alice"), w.events]).toEqual([
            "done",
            ["POST /pack_action/setActive", "GET /common/tapos/head", "POST /common/pack/Transaction", `sign ${signsFor(w.packed[0])}`, "POST /common/pack/SignedTransaction", "POST /push_transaction"],
        ]);
    });

    it("ITS HEADER IS FOR THAT HEAD: sequenced from the head's time, the head's block, and the budget for its one signature", async () => {
        const w = world();
        await w.push("bob");
        expect(taposOf(w.packed[0])).toEqual({ expiration: HEAD.headTime, flags: 2, refBlockIndex: HEAD.refBlockIndex, claimBudget: signatureBudget(HEAD.claimGasLimit, HEAD.claimGasSetup, 1) });
    });

    it("A TRANSACTION THE NODE PACKED FOR ANOTHER BLOCK IS NOT SIGNED: the key is not asked and nothing is pushed", async () => {
        const w = world({ packs: (tapos) => ({ ...tapos, refBlockIndex: tapos.refBlockIndex + 1 }) });
        expect([await w.push("carol"), w.events.filter((e) => e.startsWith("sign") || e.endsWith("/push_transaction"))]).toEqual(["the transaction's header does not name the block it would be signed for", []]);
    });

    it("REFUSED FOR ITS SEQUENCE, IT IS SIGNED AGAIN ONCE, AS A NEW SIGNING: the head is read anew, and the key is handed the hash for the transaction built then", async () => {
        const w = world({ pushes: [refused("sequence 1800000000 is not above the last of dave")] });
        expect([await w.push("dave"), w.events.filter((e) => e.endsWith("/head") || e.startsWith("sign"))]).toEqual([
            "done",
            ["GET /common/tapos/head", `sign ${signsFor(w.packed[0])}`, "GET /common/tapos/head", `sign ${signsFor(w.packed[1])}`],
        ]);
    });

    it("AFTER THE REFUSAL THAT NAMES A BLOCK NOTHING SIGNS AGAIN BY ITSELF: one head, one signature, one push, and the person reads the node's words", async () => {
        const w = world({ pushes: [refused("the transaction names a block this chain does not hold")] });
        expect([await w.push("erin"), w.events.filter((e) => e.endsWith("/head") || e.startsWith("sign") || e.endsWith("/push_transaction")).length]).toEqual(["the transaction names a block this chain does not hold", 3]);
    });
});

// A KEY AN AUTH SERVICE HAS STORED FOR THE ACCOUNT is claimed with the checker ITS RECORD holds beside that key
// (gofractally/psibase#3275): never a constant, never one worked out from the key's type.
describe("the claim's checker is the one the account's record holds beside the key", () => {
    afterEach(() => vi.unstubAllGlobals());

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
});
