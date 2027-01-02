// The first transaction of an account that no key record names yet (activation-tx.ts): what it carries, who packs
// what, which claim it is signed for, what is asked of the node and in which order, and what its sender throws.
// The loop it is sent by is held by owner-tx.test.ts; here, that this sender goes by that loop.
//
// The node is stood in for by `fetch`: its head is the vector file's and its list of checkers is the vector file's
// (doc/consensus/vectors; read, not copied). What was pushed is read back by ANOTHER packer, this host's own
// (host/transaction.ts). NO NODE SERVES THESE: nothing here is a walk.
import { sha256 } from "@noble/hashes/sha256";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";

import { signatureBudget, signedPreimage } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { readSigningHead } from "@psibase/common-lib/tapos";
import * as psio from "../../../../../../external/psio/js/src/index";
import { fromHex, toHex } from "../host/host";
import { actionsOf, claimsOf, signedOf, taposOf } from "../host/transaction";
import { numberNamed, spelt } from "../test/named";
import { type Activation, pushActivation } from "./activation-tx";
import { NotKnown } from "./push-reply";

// (The log of what this origin sent is not what is looked at here.)
vi.mock("../host/signed-log", () => ({ noteSending: () => undefined, noteResponse: () => undefined }));

const VECTORS = resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors");
const PACKED_HEAD = fromHex((JSON.parse(readFileSync(resolve(VECTORS, "signed-transaction.json"), "utf8")) as { signingHead: { packed: string }[] }).signingHead[0].packed);
const HEAD = readSigningHead(PACKED_HEAD);
/** The vector file's lists of checkers, by the name of their case: the bytes a host answers, and the entries in them. */
const LISTS = (JSON.parse(readFileSync(resolve(VECTORS, "checkers.json"), "utf8")) as { cases: { name: string; packed: string; entries: { codeHash: string }[] }[] }).cases;
const list = (name: string) => LISTS.find((c) => c.name === name)!;
/** The list of the three default checkers, verify-k1's entry first: the hash of the code that checks an account's key. */
const DEFAULTS = list("the default checker of each key type (verify-k1, verify-r1, verify-384) with the three hashes");
const K1 = DEFAULTS.entries[0].codeHash;
/** A list that has verify-r1's entry and no other: no checker for an account's key. */
const R1_ALONE = list("one entry");

const NET = { siblingOrigin: (service: string) => `https://${service}.net.example`, token: "a-token" };
// Two secp256k1 keys as the vault answers them (hex DER): the owner key, and the key the account's devices sign with.
const KEY = "3036301006072a8648ce3d020106052b8104000a0322000279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";
const ACTIVE_KEY = "3036301006072a8648ce3d020106052b8104000a03220002c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5";
const PROOF = "ab".repeat(64);
/** The packed arguments the auth service answers for `setKeys`. */
const ARGUMENTS = Uint8Array.of(1, 2, 3);
/** The app's arguments as they are handed in: sixteen bytes. */
const DATA = Uint8Array.from({ length: 16 }, (_, i) => 0xa0 + i);
const ACTIVATION: Activation = { name: "alice", app: "shop", method: "confirm", data: DATA };

/** A key as PEM text, written out by another hand than the page's: the DER in base64, in lines of 64. */
const pem = (hex: string) => `-----BEGIN PUBLIC KEY-----\n${Buffer.from(hex, "hex").toString("base64").replace(/(.{64})/g, "$1\n")}\n-----END PUBLIC KEY-----\n`;
/** `accounts::setAuthServ`'s argument and a claim, each as the format library's record of it packs one. */
const AuthServiceArgs = psio.record("setAuthServ", { authService: psio.u64 });
const ClaimRecord = psio.record("Claim", { verifier: psio.fixedBytes(32), rawData: psio.bytes });
/** What a key signs for a packed `Transaction` built for that head. */
const signsFor = (packed: Uint8Array) => toHex(sha256(signedPreimage(HEAD.refBlockId, sha256(packed))));

const IN_BLOCK = () => new Response(JSON.stringify({ outcome: "ok", level: "block" }), { status: 200 });
/** The node's refusal in its first look: status 500 and the words as text. */
const atOnce = (words: string) => () => new Response(`${words}\n`, { status: 500 });
const EXPIRED = "transaction has expired";
const bytesAnswer = (bytes: Uint8Array) => new Response(bytes as BodyInit, { status: 200, headers: { "Content-Type": "application/octet-stream" } });

/**
 * The node and the vault. `pushes`: the node's answers to the pushes, in order (after them: in a block); one that
 * throws is a push whose answer never came. `checkers`: what the page's own host answers for the list (not given:
 * the three defaults). `sign`: what the vault does when asked to sign with the owner key (not given: it answers
 * `PROOF`). `events`: every request, as the host's first label and the path, and every question to the vault, in the
 * order they happened. `packing`: each request to pack an action, with who asked and the JSON. `pushed`, `packed`:
 * the bytes of each push and the `Transaction` in it.
 */
const world = (o: { pushes?: (() => Response)[]; checkers?: () => Response; sign?: () => Promise<string> } = {}) => {
    const events: string[] = [];
    const packing: { at: string; who: string | null; json: unknown }[] = [];
    const pushed: Uint8Array[] = [];
    const packed: Uint8Array[] = [];
    const pushes = [...(o.pushes ?? [])];
    vi.stubGlobal("fetch", async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = new URL(String(input), "https://supervisor.net.example");
        const at = `${url.hostname.split(".")[0]}${url.pathname}`;
        events.push(`${init?.method ?? "GET"} ${at}`);
        if (at === "supervisor/common/tapos/head") return bytesAnswer(PACKED_HEAD);
        if (at === "supervisor/common/checkers") return (o.checkers ?? (() => bytesAnswer(fromHex(DEFAULTS.packed))))();
        if (url.pathname.startsWith("/pack_action/")) {
            packing.push({ at, who: new Headers(init?.headers).get("Authorization"), json: JSON.parse(String(init?.body)) });
            return bytesAnswer(ARGUMENTS);
        }
        if (at === "transact/push_transaction") {
            pushed.push(new Uint8Array(await (init!.body as Blob).arrayBuffer()));
            packed.push(signedOf(pushed[pushed.length - 1]).transaction);
            return (pushes.shift() ?? IN_BLOCK)();
        }
        // (Nothing else is answered: a request for anything else fails as a request, and stays in `events`.)
        throw new Error(`the node was asked ${at}`);
    });
    const signAsOwner = async (digest: Uint8Array) => {
        events.push(`sign ${toHex(digest)}`);
        return o.sign ? o.sign() : PROOF;
    };
    /** How the sending ended: "done", or what it threw. */
    const send = (what: Partial<Activation> = {}, keys: { owner?: { key: string; seq: string }; active?: { key: string; seq: string } } = {}) =>
        pushActivation(NET, { ...ACTIVATION, ...what }, { owner: keys.owner ?? { key: KEY, seq: "0" }, active: keys.active ?? { key: ACTIVE_KEY, seq: "0" }, signAsOwner }).then(
            () => "done" as const,
            (e: unknown) => e as Error,
        );
    const steps = () => events.map((e) => (e.startsWith("sign ") ? "sign" : e));
    return { events, packing, pushed, packed, send, steps };
};
/** The words of what a sending ended with, and whether it was thrown as not known. */
const said = (ended: "done" | Error) => (ended === "done" ? ended : { words: ended.message, notKnown: ended instanceof NotKnown });

afterEach(() => vi.unstubAllGlobals());

describe("the first transaction of an account that no key record names yet", () => {
    it("ONE TRANSACTION OF THREE ACTIONS, IN THIS ORDER, EACH SENT BY THE ACCOUNT: the app's, with its arguments as handed in; the auth service's setKeys, with what that service packed; the accounts service's setAuthServ, with the auth service's number", async () => {
        const w = world();
        const alice = numberNamed("alice");
        // (Read back from the numbers in the bytes: a method's number reads as its name in lower case.)
        expect([await w.send(), w.packed.map((one) => actionsOf(one).map((a) => ({ sender: a.sender, ...spelt(a), data: toHex(a.data) })))]).toEqual([
            "done",
            [
                [
                    { sender: alice, service: "shop", method: "confirm", data: toHex(DATA) },
                    { sender: alice, service: "auth-sig", method: "setkeys", data: toHex(ARGUMENTS) },
                    { sender: alice, service: "accounts", method: "setauthserv", data: toHex(AuthServiceArgs.encodeChecked({ authService: numberNamed("auth-sig") })) },
                ],
            ],
        ]);
    });

    it("THE AUTH SERVICE PACKS setKeys, ASKED AS THE GUEST THE PAGE IS: both keys as PEM text, each with the sequence the vault made it with, and no other member; nothing is asked of the accounts service", async () => {
        const w = world();
        await w.send();
        expect([w.packing, w.events.filter((e) => e.includes("accounts"))]).toEqual([
            [{ at: "auth-sig/pack_action/setKeys", who: "Bearer a-token", json: { owner: { key: pem(KEY), seq: "0" }, active: { key: pem(ACTIVE_KEY), seq: "0" } } }],
            [],
        ]);
        // (Keys the vault made with other sequences: each goes with its own.)
        const o = world();
        await o.send({}, { owner: { key: KEY, seq: "2" }, active: { key: ACTIVE_KEY, seq: "5" } });
        expect(o.packing.map((p) => p.json)).toEqual([{ owner: { key: pem(KEY), seq: "2" }, active: { key: pem(ACTIVE_KEY), seq: "5" } }]);
    });

    it("THE ONE CLAIM IS THE OWNER KEY'S, AND NAMES ITS CHECKER BY THE HASH THE HOST'S LIST HOLDS NOW FOR THE DEFAULT CHECKER OF THE KEY'S TYPE, all 32 bytes: in the transaction stands that record as the format library packs it", async () => {
        const w = world();
        await w.send();
        const record = toHex(ClaimRecord.encodeChecked({ verifier: fromHex(K1), rawData: fromHex(KEY) }));
        expect(w.packed.map((one) => [claimsOf(one).map((c) => [toHex(c.verifier), toHex(c.data)]), toHex(one).split(record).length - 1])).toEqual([[[[K1, KEY]], 1]]);
    });

    it("A LIST WITH NO ENTRY FOR THE KEY'S TYPE, AND A HOST THAT HAS NO LIST: the library's sentence; the head is not read, the key signs nothing, nothing is pushed", async () => {
        const w = world({ checkers: () => bytesAnswer(fromHex(R1_ALONE.packed)) });
        expect([said(await w.send()), w.steps()]).toEqual([
            { words: "this chain cannot check that type of key", notKnown: false },
            ["POST auth-sig/pack_action/setKeys", "GET supervisor/common/checkers"],
        ]);
        const o = world({ checkers: () => new Response("", { status: 404 }) });
        expect([said(await o.send()), o.steps()]).toEqual([
            { words: "this network does not say which code checks a key", notKnown: false },
            ["POST auth-sig/pack_action/setKeys", "GET supervisor/common/checkers"],
        ]);
    });

    it("THE ORDER, AND THE PAGES' ONE LOOP: setKeys is packed, the list of checkers is read, then the head; the owner key is handed the hash for the head's block and that transaction's id; the push carries its one proof, under the header that is not sequenced", async () => {
        const w = world();
        expect([await w.send(), w.events]).toEqual([
            "done",
            ["POST auth-sig/pack_action/setKeys", "GET supervisor/common/checkers", "GET supervisor/common/tapos/head", `sign ${signsFor(w.packed[0])}`, "POST transact/push_transaction"],
        ]);
        expect([taposOf(w.packed[0]), signedOf(w.pushed[0]).proofs.map(toHex)]).toEqual([
            { expiration: HEAD.headTime + 8n, flags: 0, refBlockIndex: HEAD.refBlockIndex, claimBudget: signatureBudget(HEAD.claimGasLimit, HEAD.claimGasSetup, 1) },
            [PROOF],
        ]);
    });

    it("REFUSED FOR ITS TIME TWICE: the one sentence for that, which is not thrown as not known; two signings and no third, and neither setKeys nor the list is asked for again", async () => {
        const w = world({ pushes: [atOnce(EXPIRED), atOnce(EXPIRED), atOnce(EXPIRED)] });
        expect([said(await w.send()), w.steps()]).toEqual([
            { words: "The network turned this down twice because of its timing. Try again.", notKnown: false },
            [
                "POST auth-sig/pack_action/setKeys",
                "GET supervisor/common/checkers",
                "GET supervisor/common/tapos/head",
                "sign",
                "POST transact/push_transaction",
                "GET supervisor/common/tapos/head",
                "sign",
                "POST transact/push_transaction",
            ],
        ]);
    });

    it("A PUSH WHOSE ANSWER NEVER CAME IS THROWN AS NOT KNOWN, in the request's own words, and nothing is signed again; a refusal is the node's words, bare, and is not", async () => {
        const w = world({
            pushes: [
                () => {
                    throw new TypeError("Failed to fetch");
                },
            ],
        });
        expect([said(await w.send()), w.steps().filter((e) => e === "sign" || e.endsWith("/push_transaction"))]).toEqual([{ words: "Failed to fetch", notKnown: true }, ["sign", "POST transact/push_transaction"]]);
        const o = world({ pushes: [atOnce("the account has keys already")] });
        expect([said(await o.send()), o.steps().filter((e) => e === "sign" || e.endsWith("/push_transaction"))]).toEqual([
            { words: "the account has keys already", notKnown: false },
            ["sign", "POST transact/push_transaction"],
        ]);
    });

    it("WHAT THE VAULT THROWS WHERE IT DOES NOT SIGN COMES THROUGH AS IT IS, the same object, and nothing is pushed", async () => {
        const notHeld = new Error("The passkey has to be used again.");
        const w = world({ sign: () => Promise.reject(notHeld) });
        const ended = await w.send();
        expect([ended === notHeld, w.pushed.length]).toEqual([true, 0]);
    });

    it("WHAT IS NOT WHOLE, OR IS NO NAME, IS NOT SENT: a key that is not whole bytes in hex, an account or an app that is no account's name, a method that is none; the node is asked nothing and the key signs nothing", async () => {
        const unread = { words: "The key of alice could not be read. Nothing was signed.", notKnown: false };
        for (const key of ["", KEY.slice(1), `${KEY.slice(0, -2)}zz`]) {
            const w = world();
            expect([said(await w.send({}, { owner: { key, seq: "0" } })), w.events], `owner ${key.slice(-6)}`).toEqual([unread, []]);
            const o = world();
            expect([said(await o.send({}, { active: { key, seq: "0" } })), o.events], `active ${key.slice(-6)}`).toEqual([unread, []]);
        }
        for (const [what, words] of [
            [{ name: "Not A Name" }, "Not A Name is not an account's name"],
            [{ app: "No App" }, "No App is not an account's name"],
            [{ method: "" }, "Missing action method"],
        ] as const) {
            const w = world();
            expect([said(await w.send(what)), w.events], words).toEqual([{ words, notKnown: false }, []]);
        }
    });
});
