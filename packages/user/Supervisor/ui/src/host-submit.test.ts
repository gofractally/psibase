// Supervisor.hostSubmit: the one path from a client plugin's transaction to
// the key store. What it refuses, it refuses itself, whatever its caller did.
import { Plugins } from "@/plugin/plugins";
import { Supervisor } from "@/supervisor";
import { TestPlugin } from "@/test/test-plugin";
import { sha256 } from "@noble/hashes/sha256";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { transactionBytes } from "@psibase/common-lib";
import { type SigningHead, readSigningHead } from "@psibase/common-lib/tapos";

import * as psio from "../../../../../external/psio/js/src/index";
import { accountNumberFromString } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { recordRequest } from "../../../Vault/ui/src/auth-record";
import { idbBackground } from "./host/background-store";
import type { Evidence } from "./host/consent";
import { keyNeededOf } from "./host/failure";
import { fakeIndexedDb } from "./host/idb-fake";
import { KEY_PLAIN, type Tapos, accountNumber, actionsOf, claimsOf, packPublishAccount, packPublishAppKey, packSetRoots, packSignedTransaction, packTransaction, signedOf, transactionOfSigned } from "./host/transaction";
import { heldPluginClock } from "./component-loading/loader";
import { methodNumber } from "./host/transaction";
import { chainMoved, queryRoundsOpen } from "./plugin/plugin-host";
import { hashText } from "./stored-checker";
import { byNumber, named, numberNamed, spelt } from "./test/named";

vi.mock("./plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins() {}
        async processPlugins() {}
        async awaitReady() {}
    },
}));

const ORIGIN = "http://tokens.psibase.localhost:8080";

// The vault is another origin's frame: what it answers is given here. (The
// cases of the first group never reach it: their `finish-tx` asks for no
// signature.)
const vault = vi.hoisted(() => ({
    request: vi.fn(),
    noteLocked: vi.fn(),
    noteMissing: vi.fn(),
    signIn: vi.fn(),
}));
vi.mock("./vault-client", () => ({
    vaultRequest: vault.request,
    vaultPage: (account: string) => `https://vault.psibase.localhost/#${account}`,
}));
vi.mock("./vault-locked", () => ({ noteVaultLocked: vault.noteLocked, noteKeyMissing: vault.noteMissing }));
vi.mock("./guest-session", async (original) => ({
    ...(await original<typeof import("./guest-session")>()),
    requestSignIn: vault.signIn,
}));

// The sealed record of who another app is entered as (the app that keeps a permission).
const sealed = vi.hoisted(() => ({ users: {} as Record<string, string | undefined> }));
vi.mock("./host/session-reader", () => ({
    readSession: async (app: string) => ({ ok: true, session: { user: sealed.users[app] ?? null, accounts: [] }, names: undefined }),
}));
vi.mock("./host/token-reader", () => ({ browserEnv: () => ({}) }));

vi.mock("./utils", () => ({
    networkNamePromise: Promise.resolve("network"),
    chainIdPromise: Promise.resolve("chain-id"),
    networkName: "network",
    chainId: "chain-id",
    isEmbedded: false,
    setQueryToken: vi.fn(),
    serviceFromOrigin: (origin: string) => new URL(origin).hostname.split(".")[0],
    parser: () => Promise.resolve({ parse: () => ({}) }),
    assert: (condition: unknown, errorMessage: string) => {
        if (!condition) throw new Error(errorMessage);
    },
    wasmFromUrl: vi.fn(),
}));

type Call = { plugin: string; method: string; params: unknown[]; caller: string | undefined };
/**
 * THE ENTRY OF THE LEGACY `transact` PLUGIN THE HOST ADDS AN ACTION BY (its interface `supervisor`): for the
 * supervisor alone, the service and the method by their two numbers, then the arguments.
 */
const ADD = "add-action";
/** Each action the host added, in order, as it handed it over: the service and the method by what the two numbers spell, the arguments, and who called. */
const addsOf = (calls: Call[]) =>
    calls.filter((c) => c.method === ADD).map((c) => ({ ...spelt({ service: c.params[0] as bigint, method: c.params[1] as bigint }), data: c.params[2] as Uint8Array, caller: c.caller }));

/**
 * A supervisor whose plugins record what they are asked. `failAt`: the add
 * that throws (from 0). `finish`: what the legacy `finish-tx` does with the
 * actions that were added (default: it signs and pushes exactly them).
 */
type Added = { sender: string; service: string; method: string; data: Uint8Array };
/** Evidence as the legacy plugin holds it once added: the claim as it is packed, and its proof. */
type Carried = { claim: { verifier: Uint8Array; data: Uint8Array }; proof: Uint8Array };
/** The key of the test's account as its claim carries it, and the signature the test's key store answers. */
// (On this branch the key store is the vault, which is asked for a key by its
// name: the keys here are real public keys, DER SubjectPublicKeyInfo of
// secp256k1, where head's were single bytes. `OTHER_KEY` stands where head
// wrote `OTHER_KEY`.)
const spki = (point: string) => Uint8Array.from(("3036301006072a8648ce3d020106052b8104000a032200" + point).match(/../g)!.map((b) => parseInt(b, 16)));
const KEY = spki("0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798");
const OTHER_KEY = spki("02c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5");
const THIRD_KEY = spki("02f9308a019258c31049344f85f89d5229b531c845836f99b08601f113bce036f9");
// (A signature is 64 bytes, and the vault's frame answers it as bytes: `sign` takes no other.)
const SIGNATURE = new Uint8Array(64).fill(7);

// THE HEAD every transaction of this file is signed for, unless a case has the node answer otherwise: the vector
// file's first (doc/consensus/vectors/signed-transaction.json; read, not copied). The node is stood in for by the
// function the frame reads its head through (`Supervisor.readHead`). NO NODE SERVES THIS HEAD YET: nothing here is
// a walk.
const PACKED_HEAD = Uint8Array.from(
    (JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as { signingHead: { packed: string }[] }).signingHead[0].packed.match(/../g)!,
    (b) => parseInt(b, 16),
);
const THE_HEAD = readSigningHead(PACKED_HEAD);
/** What a key signs for a packed `Transaction` built for that head: the hash for the head's block and the transaction's id. */
const signsFor = (packed: Uint8Array) => sha256(transactionBytes.signedPreimage(THE_HEAD.refBlockId, sha256(packed)));
/** Whether the test's `finish-tx` asks the host for the signing's head first, as every signer does. A case switches it off to show what then leaves: nothing. */
const signer = { readsHead: true };
/**
 * THE NETWORK'S KEY CHECKERS, in the cases that have the frame's own reader read them: the vector file's list of the
 * three default checkers (doc/consensus/vectors/checkers.json; read, not copied), as a node answers it.
 */
const DEFAULT_CHECKERS = (
    JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../doc/consensus/vectors/checkers.json"), "utf8")) as { cases: { name: string; packed: string; entries: { codeHash: string }[] }[] }
).cases.find((c) => c.name === "the default checker of each key type (verify-k1, verify-r1, verify-384) with the three hashes")!;
const hashBytes = (digits: string) => Uint8Array.from(digits.match(/../g)!, (b) => parseInt(b, 16));
/** THE HASH THE SIGNER OF THESE TESTS NAMES ITS KEY'S CHECKER BY, all 32 bytes: the second of that list (verify-r1's). */
const KEY_CHECKER = hashBytes(DEFAULT_CHECKERS.entries[1]!.codeHash);
/** A hash no reading of these tests holds for a key: what a claim that is not a key's names. */
const NOT_A_KEYS = new Uint8Array(32).fill(0x77);
/** An account's NUMBER written where a hash would stand: its bytes, least significant first, then zero bytes up to 32. */
const numberInAHash = (number: bigint): Uint8Array => {
    const out = new Uint8Array(32);
    new DataView(out.buffer).setBigUint64(0, number, true);
    return out;
};
/**
 * THE HASHES A KEY'S CLAIM MAY CARRY, as the frame reads them for a round's check (`Supervisor.readKeyHashes`;
 * host/key-ids.ts), each as its text: here what the sender's record holds beside its key, as the signer of these
 * tests claims it (`transactionFor`). A case gives another reading.
 */
const keyHashes = {
    read: (_user: string): readonly string[] => [hashText(KEY_CHECKER)],
    /** A case has the frame's OWN reader read them (the network's list and the sender's record, as the node of the case answers them). */
    real: false,
};
afterEach(() => {
    signer.readsHead = true;
    keyHashes.read = () => [hashText(KEY_CHECKER)];
    keyHashes.real = false;
});
/**
 * The packed `Transaction` a signer builds of these actions for the head: its header (the head's block, 8 seconds of
 * life from the head's time, a budget for the proofs of its claims), the key's claim, then the evidence's.
 * `change`: what a case's header has otherwise.
 */
const transactionFor = (
    actions: Added[],
    evidence: { claim: { verifier: Uint8Array; data: Uint8Array } }[] = [],
    key: Uint8Array | null = KEY,
    checker: Uint8Array = KEY_CHECKER,
    change: Partial<Tapos> = {},
) => {
    const claims = [...(key ? [{ verifier: checker, data: key }] : []), ...evidence.map((e) => e.claim)];
    return packTransaction(
        named(actions),
        {
            expiration: THE_HEAD.headTime + 8n,
            flags: 0,
            refBlockIndex: THE_HEAD.refBlockIndex,
            claimBudget: claims.length ? transactionBytes.signatureBudget(THE_HEAD.claimGasLimit, THE_HEAD.claimGasSetup, claims.length)! : 0,
            ...change,
        },
        claims,
    );
};

/**
 * For a `finish` that does what the real path does not: the key store asked to sign (as host:crypto asks) the hash
 * for the head's block and the packed transaction `of` (not given: the one a signer builds of what was added), and
 * bytes sent as they are.
 */
type Tools = { sign: (key?: Uint8Array, of?: Uint8Array) => Uint8Array; send: (body: Uint8Array) => void };
const supervisorWith = (
    user: string | null,
    failAt = -1,
    finish?: (added: Added[], push: (actions: Added[], evidence?: Carried[]) => void, carried: Carried[], tools: Tools) => void,
    /** The case looks at the rounds the vault's signature takes: nothing is asked ahead of its `finish`. */
    throughVault = false,
) => {
    const calls: Call[] = [];
    const supervisor = new Supervisor();
    supervisor.readHead = () => ({ status: 200, body: PACKED_HEAD });
    // THE ACCOUNT OF THESE TESTS SIGNS IN A WAY THE HOST DOES NOT MAKE A TRANSACTION FOR ITSELF (an auth service that
    // is neither auth-sig nor auth-any): its transaction is its auth service's plugin's to sign, through the legacy
    // `transact` plugin and the door, which is what this file holds. The transaction the host makes itself:
    // host-submit-made.test.ts.
    supervisor.readSigner = async () => ({ is: "other", service: "auth-other" });
    const ownReader = supervisor.readKeyHashes;
    supervisor.readKeyHashes = async (user, ask) => (keyHashes.real ? ownReader(user, ask) : keyHashes.read(user));
    let adds = 0;
    const callerNow = () =>
        (supervisor as unknown as { context?: { stack: { peek(depth: number): { service: string } | undefined } } }).context?.stack.peek(1)
            ?.service;
    const plugin = (service: string, name: string, answer: (method: string, params: unknown[]) => unknown) => {
        const made = new TestPlugin({ service, plugin: name }, { call: () => undefined });
        made.call = (_intf, method, params) => {
            calls.push({ plugin: `${service}:${name}`, method, params, caller: callerNow() });
            return answer(method, params);
        };
        return made;
    };
    let added: Added[] = [];
    /** Where in `calls` the transaction being made now began (its `start-tx`). */
    let roundStart = 0;
    /** What `add-evidence` was given, in order (the real plugin puts it after the key's claim and the signature). */
    let carried: Carried[] = [];
    const pushed: Uint8Array[] = [];
    /**
     * The key store is asked for a signature as the real path asks: host:crypto's `sign` is the supervisor's own,
     * handed the hash for the head's block and the transaction `of`. (A round the vault's question cuts off is
     * dropped from `calls`, except for the vault's own cases, which look at every round: `throughVault`.)
     */
    const sign = (key: Uint8Array = KEY, of: Uint8Array = transactionFor(added, carried)) => {
        try {
            return supervisor.sign(signsFor(of), key as unknown as string);
        } catch (e) {
            if (!throughVault && (e as Error)?.constructor?.name === "VaultSignal") calls.length = roundStart;
            throw e;
        }
    };
    // (On this branch the signature is the vault's: the first time it is
    // asked for, the call is cut off (`VaultSignal`), the vault is asked and
    // the transaction is made again. The cases of the first group are head's
    // and are about ONE making of the transaction, so for them the cut-off
    // happens HERE, before the case's own `finish` runs: the key store is
    // asked once for the signature `sign()` will ask for (the one of the
    // transaction a signer builds of what was added); the round in which
    // that is cut off is dropped from `calls`; in the round that follows the
    // answer is there, and what this asked is taken out of the record of
    // signatures made, so that the record is what the case's `finish` asked.
    // A case that pushes ANOTHER transaction has it signed in its own turn,
    // and is cut off once more for that. The vault's own cases below look at
    // every round: `throughVault`.)
    const askedAhead = () => {
        if (throughVault) return;
        sign();
        (supervisor as unknown as { hostTx?: { made: unknown[] } }).hostTx?.made.pop();
    };
    /** What the real path does at the end: the key store signs the transaction built for the head, and the signed transaction is POSTed through the supervisor's request hook. */
    const push = (actions: Added[], evidence: Carried[] = carried) => {
        const packed = transactionFor(actions, evidence);
        send(packSignedTransaction(packed, [sign(KEY, packed), ...evidence.map((e) => e.proof)]));
    };
    const send = (body: Uint8Array) => {
        const request = { uri: node.uri, method: "POST", headers: [], body: { tag: "bytes", val: body } };
        supervisor.checkOutgoing(request);
        pushed.push(body);
        node.sentTo.push(request.uri);
        node.sentBody = request.body.val;
        // The node's answer, as plugin/plugin-host.ts hands it on.
        supervisor.pushAnswered(request, { status: node.status, headers: node.headers, body: node.reply === undefined ? null : { tag: "json", val: JSON.stringify(node.reply) } });
    };
    const all = [
        plugin("host", "accounts", () => user),
        plugin("host", "auth", () => "a-token"),
        plugin("transact", "admin", (method) => {
            if (method === "start-tx") {
                roundStart = calls.length - 1;
                added = [];
                carried = [];
            }
            if (method === "finish-tx") {
                // What every signer does first: it asks the host for the signing's head (a plugin's GET of
                // /common/tapos/head inside `finish-tx` is handed to this: plugin/plugin-host.ts). Where the
                // reading gave no head the call ends here.
                if (signer.readsHead) supervisor.headForSigning();
                askedAhead();
                (finish ?? ((list, pushIt) => pushIt(list)))(added, push, carried, { sign, send });
            }
            return null;
        }),
        plugin("transact", "plugin", (method, params) => {
            if (method === "add-evidence") {
                // THE STAND-IN WRITES WHAT THE HOST HANDS IT: the record's `checker`, a hash of 32 bytes, becomes what the
                // packed claim names its code by, unchanged (the Transact plugins' record of gofractally/psibase#3275:
                // no name is handed, and the plugin turns none into a hash).
                const [claim, proof] = params as [{ checker: Uint8Array; rawData: Uint8Array }, Uint8Array];
                carried.push({ claim: { verifier: Uint8Array.from(claim.checker), data: claim.rawData }, proof });
                return null;
            }
            if (adds++ === failAt) throw new Error("the action could not be added");
            // THE STAND-IN HAS BOTH ENTRIES OF THE PLUGIN THAT ADD AN ACTION. `add-action` (its interface
            // `supervisor`): the service and the method BY NUMBER, for the supervisor alone. And a plugin's own,
            // `add-action-to-transaction`: the method by name, the service its caller. WHICH ONE THE HOST TAKES is held
            // by the first case of this file, on its own lines.
            if (method === ADD) {
                if (callerNow() !== "supervisor") throw new Error("add-action is the supervisor's alone");
                const [service, number, data] = params as [bigint, bigint, Uint8Array];
                // (Kept as this file writes an action, by what the numbers spell: `transactionFor` numbers it again by the same codec.)
                added.push({ sender: user ?? "", ...spelt({ service, method: number }), data });
            } else added.push({ sender: user ?? "", service: callerNow() ?? "", method: params[0] as string, data: params[1] as Uint8Array });
            return null;
        }),
        // The key store: it answers a signature for whatever it is asked to sign with.
        plugin("webcrypto", "plugin", (method) => (method === "sign" ? SIGNATURE.slice() : null)),
    ];
    vi.spyOn(supervisor as unknown as { doPreload: () => Promise<void> }, "doPreload").mockImplementation(async function (
        this: Supervisor,
    ) {
        const plugins = (this as unknown as { plugins: Plugins }).plugins as unknown as {
            getServiceContext: (service: string) => { plugins: TestPlugin[] };
        };
        for (const p of all) {
            const ctx = plugins.getServiceContext(p.id.service);
            if (!ctx.plugins.some((e) => e.id.plugin === p.id.plugin)) ctx.plugins.push(p);
        }
    });
    return { supervisor, calls, pushed };
};
/** What the node answers a push in these tests: its status and headers. */
const PUSH = "https://transact.psibase.localhost/push_transaction";
const node = {
    status: 200,
    headers: [] as { key: string; value: string }[],
    /** The body of the answer to a push: a PushReply (PUSH-LEVELS.md), or none. */
    reply: undefined as unknown,
    /** The address the legacy plugin posts to. */
    uri: PUSH,
    /** The addresses the requests left for, as the door left them. */
    sentTo: [] as string[],
    sentBody: undefined as unknown,
};

const action = (service: string, method = "transfer") => ({ service, method, data: new Uint8Array([1, 2, 3]) });
const txCalls = (calls: Call[]) => calls.filter((c) => c.plugin.startsWith("transact")).map((c) => c.method);
/** A transaction as the host hands it over: the broker's words with the actions, each written by name here and held by its two numbers there; `under` likewise, by its number. */
const tx = (
    actions: { service: string; method: string; data: Uint8Array }[],
    words: { confirm?: boolean; under?: string; evidence?: Evidence[] } = {},
) => ({
    actions: actions.map(byNumber),
    confirm: words.confirm ?? false,
    under: words.under === undefined ? undefined : numberNamed(words.under),
    opener: "tokens",
    ...(words.evidence ? { evidence: words.evidence } : {}),
});
/** A packed SignedTransaction of these actions, built for the head (`transactionFor`), with the key's claim and its proof; then the evidence's. */
const signedTransaction = (
    actions: Added[],
    evidence: { claim: { verifier: Uint8Array; data: Uint8Array }; proof: Uint8Array }[] = [],
    key: Uint8Array | null = KEY,
    signature: Uint8Array = SIGNATURE,
    checker: Uint8Array = KEY_CHECKER,
) => packSignedTransaction(transactionFor(actions, evidence, key, checker), [...(key ? [signature] : []), ...evidence.map((e) => e.proof)]);
const n = (name: string) => accountNumber(name)!;

describe("Supervisor.hostSubmit", () => {
    beforeEach(() => {
        node.status = 200;
        node.headers = [];
        node.reply = undefined;
        node.uri = PUSH;
        node.sentTo = [];
        vi.clearAllMocks();
        // The key store of this group answers a signature for whatever it is asked to sign with.
        vault.request.mockReset();
        vault.request.mockResolvedValue({ ok: true, value: { signature: SIGNATURE } });
        sealed.users = {};
    });
    afterEach(() => vi.restoreAllMocks());

    it("opens the older send only to Transact's own HTTP call during finish-tx under Home", () => {
        const { supervisor } = supervisorWith("alice");
        supervisor.parentOrigination = { app: "tokens", origin: ORIGIN };
        const legacy = supervisor as unknown as {
            finishTx(): void;
            getCallContext(): { stack: { push(service: string, debug: string): void; pop(): void } };
        };
        const stack = legacy.getCallContext().stack;
        const original = Object.getOwnPropertyDescriptor(window, "origin");
        Object.defineProperty(window, "origin", { configurable: true, value: ORIGIN.replace("tokens.", "supervisor.") });
        const above = [ORIGIN, ORIGIN.replace("tokens.", "home.")];
        Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: above });
        try {
            vi.spyOn(supervisor, "call").mockImplementation(args => {
                expect(args.service).toBe("transact");
                expect(args.method).toBe("finish-tx");
                stack.push(args.service, "finish-tx");
                stack.push("host", "post");
                above.pop();
                expect(supervisor.takeFinishingPush()).toBe(false);
                above.push(ORIGIN.replace("tokens.", "home."));
                stack.pop();
                stack.push("signer", "sign");
                stack.push("host", "post");
                expect(supervisor.takeFinishingPush()).toBe(false);
                stack.pop();
                stack.pop();
                stack.push("host", "post");
                expect(supervisor.takeFinishingPush()).toBe(true);
                expect(supervisor.takeFinishingPush()).toBe(false);
                stack.pop();
                stack.pop();
                throw new Error("end the test call");
            });
            expect(() => legacy.finishTx()).toThrow("end the test call");
            stack.push("supervisor", "callFunction");
            stack.push("transact", "finish-tx");
            stack.push("host", "post");
            expect(supervisor.takeFinishingPush()).toBe(false);
        } finally {
            if (original) Object.defineProperty(window, "origin", original);
            else Reflect.deleteProperty(window, "origin");
            Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: undefined });
        }
    });

    it("the test's signed transaction is one (its nested transaction is read back)", () => {
        const list = [{ sender: "alice", ...action("tokens") }];
        expect(actionsOf(transactionOfSigned(signedTransaction(list)))).toHaveLength(1);
    });

    it("signs the page's own app's actions, EACH ADDED BY ITS TWO NUMBERS through the plugin's entry that is the supervisor's alone: no name is handed to the plugin, and no service stands on the call stack for it", async () => {
        const { supervisor, calls, pushed } = supervisorWith("alice");
        // (How the submit ended is looked at LAST: what was asked of the plugin is on the lines before it.)
        const ended = await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "transfer"), action("tokens", "burn")])).then(
            () => "sent",
            (e: Error) => e.message,
        );
        // THE FAULTS: the host adds by the entry a plugin's own call comes by (the method's name handed, the service
        // its caller); or it adds by the supervisor's entry with a service standing on the call stack, which that
        // entry refuses, as the real one does (the calls end at the first add).
        expect(txCalls(calls)).toEqual(["start-tx", ADD, ADD, "finish-tx"]);
        // THE FAULT: a number is another's (the two changed places), or the arguments are not the action's.
        const data = new Uint8Array([1, 2, 3]);
        expect(calls.filter((c) => c.plugin === "transact:plugin").map((c) => c.params)).toEqual([
            [n("tokens"), methodNumber("transfer"), data],
            [n("tokens"), methodNumber("burn"), data],
        ]);
        // THE FAULT: the actions are added as they should be, and the submit is not answered as sent.
        expect([ended, pushed.length]).toEqual(["sent", 1]);
    });

    it("THE KEY'S CLAIM IS HELD TO THE HASHES THE ROUND'S CHECK READ, WHOLE (gofractally/psibase#3275): a claim whose hash that reading lacks is not pushed, though the reading holds one that differs from it in its last byte only", async () => {
        keyHashes.read = () => [hashText(Uint8Array.of(...KEY_CHECKER.subarray(0, 31), KEY_CHECKER[31]! ^ 1))];
        const { supervisor, pushed } = supervisorWith("alice");
        const ended = await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])).then(
            () => "sent",
            (e: Error) => e.message,
        );
        expect([ended, pushed.length]).toEqual([expect.stringMatching(/^host: the transaction about to be sent is not the one that was checked: this account signs with a claim that is not a key's/), 0]);
    });

    it("the hashes are read for the sender by each round's check; where they cannot be read nothing is started and nothing is signed", async () => {
        const users: string[] = [];
        keyHashes.read = (user) => (users.push(user), [hashText(KEY_CHECKER)]);
        const first = supervisorWith("alice");
        const checks = vi.spyOn(first.supervisor as unknown as { checkHostSubmit: (...a: unknown[]) => Promise<unknown> }, "checkHostSubmit");
        await first.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        // (Two rounds: the first is cut off for the signature, and the transaction is made again.)
        expect([users, checks.mock.calls.length, first.pushed.length]).toEqual([["alice", "alice"], 2, 1]);
        keyHashes.read = () => {
            throw new Error("this network does not say which code checks a key");
        };
        const { supervisor, calls, pushed } = supervisorWith("alice");
        const signedBefore = vault.request.mock.calls.length;
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(/this network does not say which code checks a key: nothing is signed$/);
        expect([txCalls(calls), pushed.length, vault.request.mock.calls.length - signedBefore]).toEqual([[], 0, 0]);
    });

    // A SEQUENCED TRANSACTION THAT LOST ITS SEQUENCE (gofractally/psibase#2512): the legacy `transact` plugin sent it,
    // the node refused it because a transaction of the account signed elsewhere used the sequence, and the plugin says
    // so in its own words (a plugin's error, as the glue throws it). The submit is made again, ONCE.
    const elsewhere = () =>
        Object.assign(new Error("ComponentError"), {
            payload: { code: 0, message: "Another transaction of alice was signed elsewhere a moment ago: try again.", producer: { service: "transact", plugin: "admin" } },
        });

    it("a transaction refused for its sequence is signed again once: each push is the checked one, and the submit ends well", async () => {
        let finishes = 0;
        const { supervisor, calls, pushed } = supervisorWith("alice", -1, (added, push) => {
            push(added);
            if (finishes++ === 0) throw elsewhere();
        });
        const actions = [action("tokens", "transfer"), action("tokens", "burn")];
        await supervisor.hostSubmit(ORIGIN, "alice", tx(actions));
        expect(finishes).toBe(2);
        // Two transactions left, one for each signing; both have exactly the checked actions.
        expect(pushed).toHaveLength(2);
        for (const sent of pushed) expect(actionsOf(transactionOfSigned(sent))).toEqual(actionsOf(packTransaction(named(actions.map((a) => ({ sender: "alice", ...a }))))));
        // The second making began again from `start-tx`.
        expect(txCalls(calls).filter((m) => m === "start-tx").length).toBeGreaterThanOrEqual(2);
        // Nothing of the submit is left open.
        expect((supervisor as unknown as { hostTx?: unknown }).hostTx).toBeUndefined();
        expect(queryRoundsOpen()).toBe(false);
    });

    it("refused for its sequence a second time, it is not signed a third time: the person reads the plugin's sentence", async () => {
        let finishes = 0;
        const { supervisor, pushed } = supervisorWith("alice", -1, (added, push) => {
            finishes++;
            push(added);
            throw elsewhere();
        });
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(
            /^chain: Another transaction of alice was signed elsewhere a moment ago: try again\.$/,
        );
        expect(finishes).toBe(2);
        expect(pushed).toHaveLength(2);
    });

    it("the words alone sign nothing again: a call that says them and sent nothing fails as it is", async () => {
        let finishes = 0;
        const { supervisor, pushed } = supervisorWith("alice", -1, () => {
            finishes++;
            throw elsewhere();
        });
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(/signed elsewhere a moment ago/);
        expect(finishes).toBe(1);
        expect(pushed).toEqual([]);
    });

    it("THE SIGNED TRANSACTION'S ACTION LIST EQUALS THE CHECKED LIST EXACTLY: nothing is added", async () => {
        const { supervisor, pushed } = supervisorWith("alice");
        const actions = [action("tokens", "transfer"), action("tokens", "burn")];
        await supervisor.hostSubmit(ORIGIN, "alice", tx(actions));
        const sent = actionsOf(transactionOfSigned(pushed[0]));
        expect(sent).toEqual(actionsOf(packTransaction(named(actions.map((a) => ({ sender: "alice", ...a }))))));
    });

    it("refuses to send a transaction that is not the checked one: an action appended, one missing, one changed; and a second transaction", async () => {
        const extra: Added = { sender: "alice", service: "tokens", method: "transfer", data: new Uint8Array([9]) };
        const cases: [string, (added: Added[], push: (a: Added[]) => void) => void][] = [
            ["appended", (added, push) => push([...added, extra])],
            ["prepended", (added, push) => push([extra, ...added])],
            ["missing", (added, push) => push(added.slice(1))],
            ["changed", (added, push) => push([{ ...added[0], data: new Uint8Array([1, 2, 4]) }, ...added.slice(1)])],
            ["another sender", (added, push) => push(added.map((a) => ({ ...a, sender: "bob" })))],
        ];
        for (const [name, finish] of cases) {
            const { supervisor, pushed } = supervisorWith("alice", -1, finish);
            await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "a"), action("tokens", "b")])), name).rejects.toThrow(
                /not the one that was checked/,
            );
            expect(pushed, name).toEqual([]);
        }
        const twice = supervisorWith("alice", -1, (added, push) => {
            push(added);
            push(added);
        });
        await expect(twice.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(/one transaction is sent/);
        expect(twice.pushed).toHaveLength(1);
        // What is not a signed transaction at all.
        const { supervisor } = supervisorWith("alice", -1, () => {
            supervisor.checkOutgoing({ uri: "/push_transaction", method: "POST", headers: [], body: { tag: "bytes", val: new Uint8Array([1, 2, 3]) } });
        });
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(/not the one that was checked/);
    });

    it("the guard is this transaction's only: afterwards a legacy call's push is as before", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        // No host transaction is open: any request passes, of any content.
        expect(() =>
            supervisor.checkOutgoing({ uri: "/push_transaction", method: "POST", headers: [], body: { tag: "bytes", val: new Uint8Array([1]) } }),
        ).not.toThrow();
        // And after one that was refused or failed.
        const failing = supervisorWith("alice", 0);
        await expect(failing.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow();
        expect((failing.supervisor as unknown as { hostTx: unknown }).hostTx).toBeUndefined();
        expect((supervisor as unknown as { hostTx: unknown }).hostTx).toBeUndefined();
        void calls;
    });

    // THE PUBLICATION SUFFIX (host/consent.ts): the user's keys, added by the host after what the plugins built. This
    // side asks the vault itself, ONCE, before its rounds, and every round's check compares with that answer.
    describe("a transaction that ends in a publication", () => {
        const FIRST = "03" + "66".repeat(64);
        const PLAIN = "02" + "44".repeat(32);
        const EXTENDED = "03" + "55".repeat(64);
        const bytesOf = (hex: string) => Uint8Array.from(hex.match(/../g)!, (b) => parseInt(b, 16));
        const pubAccount = () => ({ service: "key-roots", method: "publishAccount", data: packPublishAccount(bytesOf(FIRST)) });
        const pubKey = (app = "tokens", key = PLAIN) => ({ service: "key-roots", method: "publishAppKey", data: packPublishAppKey(accountNumber(app)!, KEY_PLAIN, bytesOf(key)) });
        /** The vault beside this frame: alice's keys in `tokens`, and a signature for anything else. `refuse`: its code for the keys. */
        /** `roots`: the account's two older key roots as this vault says them (none: it says the keys and no roots). */
        const ENC = "02" + "11".repeat(64);
        const SIG = "03" + "22".repeat(64);
        const pubRoots = (enc = ENC, sig = SIG) => ({ service: "key-roots", method: "set", data: packSetRoots(bytesOf(enc), bytesOf(sig)) });
        const vaultSays = (refuse?: string, roots?: { enc: string; sig: string }) => {
            const asked: { account: string; op: string; app?: string; label?: string }[] = [];
            // (As the vault's frame answers: every key and the signature as BYTES, and the check compares bytes.)
            vault.request.mockImplementation(async (_service: string, _as: string, request: { op: string; account: string; app?: string; label?: string }) => {
                if (request.op === "ks/roots") return roots && request.account === "alice" ? { ok: true, value: { enc: bytesOf(roots.enc), sig: bytesOf(roots.sig) } } : { ok: false, code: "invalid-input" };
                if (!request.op.startsWith("ks/account-keys") && !request.op.startsWith("ks/app-")) return { ok: true, value: { signature: SIGNATURE } };
                asked.push({ account: request.account, op: request.op, ...(request.app ? { app: request.app, label: request.label } : {}) });
                if (refuse) return { ok: false, code: refuse };
                if (request.account !== "alice") return { ok: false, code: "not-here" };
                return request.op === "ks/account-keys"
                    ? { ok: true, value: { firstContact: bytesOf(FIRST) } }
                    : { ok: true, value: { key: bytesOf(request.op === "ks/app-pub" && request.app === "tokens" ? PLAIN : request.op === "ks/app-xpub" && request.app === "tokens" ? EXTENDED : "02" + "99".repeat(request.op === "ks/app-pub" ? 32 : 64)) } };
            });
            return asked;
        };

        it("IS SIGNED END TO END: the page's own action, then the account's first-contact key and the user's key in the page's app; what is pushed has them last, byte for byte", async () => {
            const asked = vaultSays();
            const { supervisor, calls, pushed } = supervisorWith("alice");
            const list = [action("tokens", "transfer"), pubAccount(), pubKey()];
            await supervisor.hostSubmit(ORIGIN, "alice", tx(list));
            expect(pushed).toHaveLength(1);
            const sent = actionsOf(transactionOfSigned(pushed[0]));
            expect(sent.map((a) => [a.service, a.method])).toEqual([
                [accountNumber("tokens"), methodNumber("transfer")],
                [accountNumber("key-roots"), methodNumber("publishAccount")],
                [accountNumber("key-roots"), methodNumber("publishAppKey")],
            ]);
            expect(sent[1].data).toEqual(list[1].data);
            expect(sent[2].data).toEqual(list[2].data);
            // Each added as its own service's, as every action is.
            expect(addsOf(calls).map((a) => a.service)).toEqual(["tokens", "key-roots", "key-roots"]);
            // The vault was asked ONCE for the keys (three questions), for the account that signs and the page's app.
            expect(asked).toEqual([
                { account: "alice", op: "ks/account-keys" },
                { account: "alice", op: "ks/app-pub", app: "tokens", label: "enc" },
                { account: "alice", op: "ks/app-xpub", app: "tokens", label: "enc" },
            ]);
        });

        it("THE ACCOUNT'S TWO OLDER KEY ROOTS (`set`) ARE SIGNED END TO END through this frame's rounds: first of the suffix, byte for byte what the vault beside this frame says; any other `set` is refused and nothing is started", async () => {
            vaultSays(undefined, { enc: ENC, sig: SIG });
            const { supervisor, calls, pushed } = supervisorWith("alice", -1, undefined, true);
            const list = [action("tokens", "transfer"), pubRoots(), pubAccount(), pubKey()];
            await supervisor.hostSubmit(ORIGIN, "alice", tx(list));
            expect(pushed).toHaveLength(1);
            const sent = actionsOf(transactionOfSigned(pushed[0]));
            expect(sent.map((a) => [a.service, a.method])).toEqual([
                [accountNumber("tokens"), methodNumber("transfer")],
                [accountNumber("key-roots"), methodNumber("set")],
                [accountNumber("key-roots"), methodNumber("publishAccount")],
                [accountNumber("key-roots"), methodNumber("publishAppKey")],
            ]);
            expect(sent[1].data).toEqual(list[1].data);
            expect(addsOf(calls).map((a) => a.service).slice(0, 4)).toEqual(["tokens", "key-roots", "key-roots", "key-roots"]);
            // REFUSED, each before anything is started: roots that are not this vault's (the two swapped; another
            // pair), one byte changed, a vault that says the keys and no roots, and `set` alone.
            const flipped = pubRoots();
            flipped.data = Uint8Array.from(flipped.data);
            flipped.data[flipped.data.length - 1] ^= 1;
            const refused = async (list: { service: string; method: string; data: Uint8Array }[], why: RegExp) => {
                const made = supervisorWith("alice");
                await expect(made.supervisor.hostSubmit(ORIGIN, "alice", tx(list))).rejects.toThrow(why);
                expect(txCalls(made.calls)).toEqual([]);
                expect(made.pushed).toHaveLength(0);
            };
            for (const wrong of [flipped, pubRoots(SIG, ENC), pubRoots("02" + "33".repeat(64), SIG)]) await refused([action("tokens"), wrong], /publication: the key roots in the publication are not the account's two as your vault makes them/);
            await refused([pubRoots()], /a publication rides a transaction the user is making/);
            vaultSays();
            await refused([action("tokens"), pubRoots()], /publication: the key roots in the publication are not the account's two as your vault makes them/);
        });

        it("the keys are asked ONCE whatever the rounds: the vault's signature takes a second round, and the check of each compares with the one answer", async () => {
            const asked = vaultSays();
            const { supervisor, pushed } = supervisorWith("alice", -1, undefined, true);
            await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens"), pubKey()]));
            expect(pushed).toHaveLength(1);
            expect(asked).toHaveLength(3);
        });

        it("REFUSED: one byte of the key changed; another app's row; a key that is not the vault's. Nothing is started", async () => {
            vaultSays();
            const flipped = pubKey();
            flipped.data = Uint8Array.from(flipped.data);
            flipped.data[flipped.data.length - 1] ^= 1;
            for (const last of [flipped, pubKey("chat"), pubKey("tokens", "02" + "99".repeat(32))]) {
                const { supervisor, calls, pushed } = supervisorWith("alice");
                await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens"), last]))).rejects.toThrow(/publication: the key in the publication is not your key in tokens/);
                expect(txCalls(calls)).toEqual([]);
                expect(pushed).toHaveLength(0);
            }
            const first = pubAccount();
            first.data = Uint8Array.from(first.data);
            first.data[20] ^= 1;
            const { supervisor, pushed } = supervisorWith("alice");
            await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens"), first, pubKey()]))).rejects.toThrow(/publication: the first-contact key/);
            expect(pushed).toHaveLength(0);
        });

        it("REFUSED: alone; and where the vault did not say the keys. Only a LOCKED vault says to open it", async () => {
            vaultSays();
            const alone = supervisorWith("alice");
            await expect(alone.supervisor.hostSubmit(ORIGIN, "alice", tx([pubKey()]))).rejects.toThrow(/a publication rides a transaction the user is making/);
            vaultSays("locked");
            const locked = supervisorWith("alice");
            await expect(locked.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens"), pubKey()]))).rejects.toThrow(/^vault-locked: your vault is locked on this device/);
            expect(locked.pushed).toHaveLength(0);
            vaultSays("not-here");
            const apart = supervisorWith("alice");
            await expect(apart.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens"), pubKey()]))).rejects.toThrow(/^publication: your vault could not say your keys on this device/);
            expect(apart.pushed).toHaveLength(0);
        });

        it("EVERY ROUND'S CHECK COMPARES WITH WHAT WAS ASKED BEFORE THEM (`checkHostSubmit`'s `own`): another answer there, and the same transaction is refused", async () => {
            vaultSays();
            const run = async (own: unknown) => {
                const { supervisor, pushed } = supervisorWith("alice");
                (supervisor as unknown as { ownKeysOfSubmit(): Promise<unknown> }).ownKeysOfSubmit = async () => own;
                const done = await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens"), pubKey()])).then(
                    () => "signed",
                    (e: Error) => e.message,
                );
                return [done, pushed.length];
            };
            const own = { firstContact: bytesOf(FIRST), plain: bytesOf(PLAIN), extended: bytesOf(EXTENDED) };
            expect(await run(own)).toEqual(["signed", 1]);
            expect(await run(undefined)).toEqual(["publication: your vault could not say your keys on this device", 0]);
            expect(await run({ unsaid: "locked" })).toEqual(["vault-locked: your vault is locked on this device: open it with your passkey", 0]);
            expect((await run({ ...own, plain: bytesOf("02" + "99".repeat(32)) }))[0]).toMatch(/^publication: the key in the publication is not your key in tokens/);
            // (The true key as hex is no key: the check takes bytes.)
            expect(await run({ ...own, plain: PLAIN })).toEqual(["publication: the key in the publication is not your key in tokens as your vault makes it", 0]);
        });

        it("the vault is asked for no keys where there is no suffix", async () => {
            const asked = vaultSays();
            const { supervisor } = supervisorWith("alice");
            await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
            expect(asked).toEqual([]);
        });
    });

    it("THE CHECK is made before anything is started: another service's action is refused", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("symbol")]))).rejects.toThrow(/another service is not signed for a page of tokens/);
        expect(txCalls(calls)).toEqual([]);
    });

    it("refuses a mixed list whole: the page's own action is not sent either", async () => {
        const { supervisor, calls, pushed } = supervisorWith("alice");
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens"), action("auth-sig", "setKey")]))).rejects.toThrow(/another service/);
        expect(txCalls(calls)).toEqual([]);
        expect(pushed).toEqual([]);
    });

    it("refuses an empty list: no empty transaction is signed", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([]))).rejects.toThrow(/no action/);
        expect(calls).toEqual([]);
    });

    it("refuses what needs the user's confirmation, and `under` with it, before any plugin is loaded", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")], { confirm: true }))).rejects.toThrow(/^declined/);
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("symbol")], { confirm: true, under: "symbol" }))).rejects.toThrow(/^declined/);
        expect(calls).toEqual([]);
    });

    it("STANDING: signed on the owning plugin's word (`under`) while the granting app is entered as the user: this place keeps no record of a grant", async () => {
        const pay = tx([action("symbol", "pay")], { under: "symbol" });
        const { supervisor, calls, pushed } = supervisorWith("alice");
        // The granting app is entered as nobody in this browser.
        await expect(supervisor.hostSubmit(ORIGIN, "alice", pay)).rejects.toThrow(/not-signed-in: symbol, which keeps the permission/);
        expect(txCalls(calls)).toEqual([]);
        sealed.users = { symbol: "alice" };
        await supervisor.hostSubmit(ORIGIN, "alice", pay);
        expect(pushed).toHaveLength(1);
        expect(addsOf(calls).map((a) => a.service)).toEqual(["symbol"]);
        // The granting app logged out, or entered as another account, in this browser.
        sealed.users = { symbol: "bob" };
        await expect(supervisor.hostSubmit(ORIGIN, "alice", pay)).rejects.toThrow(/not-signed-in: symbol, which keeps the permission/);
        expect(pushed).toHaveLength(1);
        // An action that is not the service's whose plugin spoke: a plugin speaks for its own service only.
        sealed.users = { symbol: "alice" };
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("nft", "debit")], { under: "symbol" }))).rejects.toThrow(/an action of another service is not signed under a standing permission of symbol/);
        // Never for an account-control service, whatever its plugin said.
        sealed.users = { "auth-sig": "alice" };
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("auth-sig", "setKey")], { under: "auth-sig" }))).rejects.toThrow(/never signed under a standing permission/);
    });

    describe("EVIDENCE (a plugin's `submit_with`)", () => {
        const BRIDGE = "http://bridge.psibase.localhost:8080";
        /** A piece written by name, as the host holds it: the verify service (an account, or `app+255`) and who attached it, each by its number. */
        const piece = (verifyService = "bridgev", claim = Uint8Array.of(7, 7), proof = Uint8Array.of(9, 9, 9), by = "bridge"): Evidence => ({
            verifyService: accountNumberFromString(verifyService),
            claim,
            proof,
            by: accountNumberFromString(by),
        });
        /**
         * The chain, as the list's requests see it (host/verifiers.ts): `own` owns the app
         * `bridge` and installed a package that lists it with `bridgev`, which `own` still owns
         * (both under auth-delg). `reachable` false: the node answers nothing. `during`: called
         * with each of the list's requests while the check waits for it. `validators`: the
         * SUB-ACCOUNTS that are accounts (no other is), each with its code row at `setcode`.
         * `world`: what the node answers otherwise than the usual: the code row of an account (`codes`; null: none),
         * the packed list of key checkers (`listed`), and the sender's record as the auth service answers the frame's
         * prepared question (`recorded`: the answer's bytes; `unanswered`: the reply is a failure, whatever its body
         * holds): these are read only by a case that has the frame's own reader of the key hashes.
         */
        type CodeRow = { codeHash: string; vmType: number; flags: string[] };
        /** The hash of the code an account of these tests holds, as `setcode` writes one (64 digits, in capitals), and the same as the 32 bytes a claim names that code by. */
        const hashOf = (account: string) => Array.from(sha256(new TextEncoder().encode(`the code of ${account}`)), (b) => b.toString(16).padStart(2, "0")).join("").toUpperCase();
        const codeOf = (account: string) => hashBytes(hashOf(account));
        /** An account's code row as a chain has it for a verify service of an app: code of the kind 0, and NO FLAG. */
        const codeRow = (account: string, codeHash = hashOf(account)): CodeRow => ({ codeHash, vmType: 0, flags: [] });
        /** What the host hands the signer for a piece: the Transact plugins' claim record, `checker` the hash of the code the account holds, all 32 bytes. */
        const handed = (account: string, rawData: Uint8Array, codeHash = hashOf(account)) => ({ checker: hashBytes(codeHash), rawData });
        const chain = (
            reachable = true,
            during?: (query: string) => void,
            validators: Record<string, CodeRow> = {},
            world: { codes?: Record<string, CodeRow | null>; listed?: Uint8Array; recorded?: Uint8Array; unanswered?: boolean } = {},
        ) => {
            const asked: string[] = [];
            const codes: Record<string, CodeRow | null> = { bridgev: codeRow("bridgev"), bridge: codeRow("bridge"), ...validators, ...world.codes };
            vi.stubGlobal(
                "fetch",
                vi.fn(async (url: string, init?: { body?: unknown }) => {
                    const body = typeof init?.body === "string" ? init.body : "";
                    // (For the frame's own reader of the key hashes: the network's list, as bytes, and the sender's record.)
                    if (String(url).endsWith("/common/checkers"))
                        return { status: 200, headers: new Headers({ "Content-Type": "application/octet-stream" }), arrayBuffer: async () => (world.listed ?? new Uint8Array(0)).slice().buffer };
                    if (String(url).endsWith("/pql")) return { ok: !world.unanswered, arrayBuffer: async () => (world.recorded ?? new Uint8Array(0)).slice().buffer };
                    // (The supervisor asks other things of the node too: only these are the list's and the code's.)
                    const ofTheList = body.includes("installed(") || body.includes("owner(account:") || body.includes("getAccount(") || body.includes("code(account:");
                    if (!ofTheList) return { ok: true, json: async () => ({ data: { depsFor: null } }), text: async () => "{}" };
                    asked.push(body);
                    during?.(body);
                    const one = body.includes("getAccount(") ? { authService: "auth-delg" } : { owner: "own" };
                    const named = /\((?:accountName|account): "([^"]+)"\)/.exec(body)?.[1] ?? "";
                    // (Of a code row EXACTLY THE MEMBERS THE QUESTION NAMES, as the node answers.)
                    const members = /\) \{ ([a-zA-Z ]+) \} \}$/.exec(body)?.[1]?.split(" ") ?? [];
                    const row = codes[named] as Record<string, unknown> | null | undefined;
                    const data = body.includes("code(account:")
                        ? { code: row ? Object.fromEntries(members.map((member) => [member, row[member]])) : null }
                        : body.includes("installed(")
                        ? { installed: { edges: [{ node: { owner: "own", accounts: ["bridge", "bridgev"], services: ["bridge", "bridgev"] } }, { node: { owner: "mallory", accounts: ["bridge", "evilv"], services: ["bridge", "evilv"] } }], pageInfo: { hasNextPage: false, endCursor: "" } } }
                        : body.includes("a0:")
                          ? { a0: one }
                          : body.includes("getAccount(")
                            ? { getAccount: named.includes("+") && !(named in validators) ? null : one }
                            : { owner: one };
                    return { ok: reachable, json: async () => ({ data: { depsFor: null } }), text: async () => JSON.stringify({ data }) };
                }),
            );
            return asked;
        };
        const deposit = [action("bridge", "deposit")];

        it("is added after the actions, under the page's app's name, piece by piece in the plugin's order, EACH WITH THE HASH OF THE CODE ITS ACCOUNT HOLDS, which the host read; what leaves has the key's claim and proof, then exactly the evidence's", async () => {
            const asked = chain();
            const { supervisor, calls, pushed } = supervisorWith("alice");
            const evidence = [piece("bridgev", Uint8Array.of(1), Uint8Array.of(2, 3)), piece("bridge", Uint8Array.of(4, 5), Uint8Array.of(6))];
            await supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence }));
            expect(txCalls(calls)).toEqual(["start-tx", ADD, "add-evidence", "add-evidence", "finish-tx"]);
            const adds = calls.filter((c) => c.method === "add-evidence");
            expect(adds.map((c) => c.caller)).toEqual(["bridge", "bridge"]);
            // ONLY THE HOST WRITES THE HASH: the plugin named two accounts; the signer is handed 32 bytes for each, and no name.
            expect(adds.map((c) => c.params)).toEqual([
                [handed("bridgev", Uint8Array.of(1)), Uint8Array.of(2, 3)],
                [handed("bridge", Uint8Array.of(4, 5)), Uint8Array.of(6)],
            ]);
            expect(pushed).toHaveLength(1);
            const { transaction, proofs } = signedOf(pushed[0]);
            expect(claimsOf(transaction).map((c) => hashText(c.verifier))).toEqual([KEY_CHECKER, codeOf("bridgev"), codeOf("bridge")].map(hashText));
            expect(proofs.slice(1)).toEqual([Uint8Array.of(2, 3), Uint8Array.of(6)]);
            // The list was the chain's word, read where the key is: the app's auth service and owner, the installed packages, the auth services and owners now.
            for (const part of ['getAccount(accountName: "bridge")', 'owner(account: "bridge")', "installed(", 'a0: getAccount(accountName: "bridgev")', 'a0: owner(account: "bridgev")'])
                expect(asked.some((q) => q.includes(part)), part).toBe(true);
            // THE CODE EACH NAMED ACCOUNT HOLDS, read by each round's check (two rounds: the first is cut off for the
            // signature), with the hash and the kind of the code; and NO QUESTION OF THE CHECK NAMES A FLAG.
            expect([asked.filter((q) => q.includes("code(account:")), asked.filter((q) => q.includes("flags"))]).toEqual([
                ['{ code(account: "bridgev") { codeHash vmType } }', '{ code(account: "bridge") { codeHash vmType } }', '{ code(account: "bridgev") { codeHash vmType } }', '{ code(account: "bridge") { codeHash vmType } }'],
                [],
            ]);
        });

        it("THE APP'S OWN VALIDATOR (`bridge+255`; gofractally/psibase#2954) CARRIES NO FLAG AND IS SIGNED FOR: handed to the signer with the hash of its code, for a person signed in by a readable and by a hashed name; ONE WHOSE CODE IS A KEY CHECKER'S is refused before anything is started", async () => {
            const users = ["alice", "carol-whose-name-is-long"];
            // (Both people compared together: a fault shows each it turns.)
            const got: unknown[] = [];
            for (const user of users) {
                chain(true, undefined, { "bridge+255": codeRow("bridge+255") });
                const { supervisor, calls } = supervisorWith(user);
                const outcome = await supervisor.hostSubmit(BRIDGE, user, tx(deposit, { evidence: [piece("bridge+255", Uint8Array.of(1), Uint8Array.of(2, 3))] })).then(
                    () => "sent",
                    (e) => String(e),
                );
                // (Sent: the door compared the claim the signer packed from the 32 bytes it was handed with the hash that was checked.)
                const adds = calls.filter((c) => c.method === "add-evidence").map((c) => [c.caller, c.params]);
                // The same piece where the hash of the validator's code is one a key's claim of the sender may carry: refused before anything is started.
                keyHashes.read = () => [KEY_CHECKER, codeOf("bridge+255")].map(hashText);
                const not = supervisorWith(user);
                const refused = await not.supervisor.hostSubmit(BRIDGE, user, tx(deposit, { evidence: [piece("bridge+255")] })).then(
                    () => "sent",
                    (e) => String(e),
                );
                keyHashes.read = () => [hashText(KEY_CHECKER)];
                got.push({ user, noFlag: [outcome, adds], keyChecker: [refused, txCalls(not.calls), not.pushed] });
            }
            expect(got).toEqual(
                users.map((user) => ({
                    user,
                    noFlag: ["sent", [["bridge", [handed("bridge+255", Uint8Array.of(1)), Uint8Array.of(2, 3)]]]],
                    keyChecker: [expect.stringMatching(/evidence: bridge\+255 holds code that checks a key: a key's checker checks signatures, not evidence$/), [], []],
                })),
            );
        });

        /**
         * The sender's record as the auth service answers the frame's prepared question: the bytes of its own vector
         * file (read, not copied: packages/system/AuthSig/test/vectors/record-pql.json), and what it states the record
         * holds beside the owner key.
         */
        const recordOfAlice = () =>
            (JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../system/AuthSig/test/vectors/record-pql.json"), "utf8")) as { cases: { account: string; answer: string; record: { owner: { checker: string } } | null }[] }).cases.find((c) => c.account === "alice")!;
        /**
         * HOW A SUBMIT OF ONE PIECE OF `bridgev` ENDS WHERE `bridgev` HOLDS CODE OF THIS HASH, by the frame's own
         * readers: the network's list is the vector file's three default checkers, the second of which is the hash
         * the signer of these tests claims for its key (`transactionFor`); the sender's record is the vector file's,
         * or the answer a case hands (`recorded`, as hex). Answers how it ended, whether anything was started, and
         * how many transactions left.
         */
        const endedWhereBridgevHolds = async (codeHash: string, recorded = recordOfAlice().answer) => {
            keyHashes.real = true;
            chain(true, undefined, {}, { listed: hashBytes(DEFAULT_CHECKERS.packed), recorded: hashBytes(recorded), codes: { bridgev: codeRow("bridgev", codeHash) } });
            const { supervisor, calls, pushed } = supervisorWith("alice");
            // (The token the frame holds for the person's queries, which its questions to the node carry.)
            vi.spyOn(supervisor as unknown as { getActiveQueryToken: () => string | undefined }, "getActiveQueryToken").mockReturnValue("t0k");
            const ended = await supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence: [piece()] })).then(
                () => "sent",
                (e: Error) => e.message,
            );
            return [ended, txCalls(calls).length > 0, pushed.length];
        };

        it("EVIDENCE NEVER NAMES A KEY CHECKER, BY THE HASH OF ITS CODE, as the frame's own readers say it: an account that holds a copy of the code a checker account holds today is refused before anything is started; code whose hash differs from that one in its last byte only, and any other code, is signed for", async () => {
            // (The first of the list, verify-k1's, as `setcode` writes a hash; and the same but for its last byte.)
            const listed = DEFAULT_CHECKERS.entries[0]!.codeHash.toUpperCase();
            const butItsLastByte = listed.slice(0, 62) + (listed.endsWith("00") ? "01" : "00");
            const got = [await endedWhereBridgevHolds(listed), await endedWhereBridgevHolds(butItsLastByte), await endedWhereBridgevHolds(hashOf("bridgev"))];
            expect(got).toEqual([[expect.stringMatching(/evidence: bridgev holds code that checks a key/), false, 0], ["sent", true, 1], ["sent", true, 1]]);
            // WHAT THE FRAME ASKED FOR THE RECORD (of the last world): the prepared question for the sender and nobody
            // else, POSTed to the auth service's `/pql` with the person's token, never out of a cache; every round's
            // check asks the same.
            const asked = (vi.mocked(fetch).mock.calls as unknown as [string, { method: string; cache: string; headers: Record<string, string>; body: Uint8Array }][])
                .filter(([url]) => String(url).endsWith("/pql"))
                .map(([url, init]) => [new URL(url).hostname.split(".")[0], new URL(url).pathname, init.method, init.cache, init.headers["Content-Type"], init.headers.Authorization, Array.from(init.body, (b) => b.toString(16).padStart(2, "0")).join("")].join(" | "));
            expect([...new Set(asked)]).toEqual([["auth-sig", "/pql", "POST", "no-store", "application/x-pql", "Bearer t0k", Array.from(recordRequest("alice"), (b) => b.toString(16).padStart(2, "0")).join("")].join(" | ")]);
        });

        it("EVIDENCE NEVER NAMES A KEY CHECKER, BY THE HASH OF ITS CODE, as the frame's own readers say it: an account that holds a copy of the code the sender's record holds beside a key is refused before anything is started", async () => {
            // BY THE RECORD ALONE, not by the list: the record handed here is the file's answer with the hash beside
            // alice's owner key written over, wherever the answer holds it, by one made up here (of a text that is no
            // code), and the list of this world does not hold that one.
            const { answer, record } = recordOfAlice();
            const madeUp = hashText(sha256(new TextEncoder().encode("a text that is no checker's code")));
            expect(DEFAULT_CHECKERS.entries.map((entry) => entry.codeHash), "the list this world hands").not.toContain(madeUp);
            // (bridgev's code by that hash, as `setcode` writes one.)
            expect(await endedWhereBridgevHolds(madeUp.toUpperCase(), answer.split(record!.owner.checker).join(madeUp))).toEqual([expect.stringMatching(/evidence: bridgev holds code that checks a key/), false, 0]);
        });

        it("WHERE THE SENDER'S RECORD DID NOT COME NOTHING IS SIGNED, by the frame's own reader: a node that does not answer the prepared question is not 'an account with no record'; the same node answering it, the transaction leaves", async () => {
            keyHashes.real = true;
            // (The network's list: the vector file's, which holds the hash the signer of these tests claims for its key. The record: the vector file's, as above.)
            const packedList = hashBytes(DEFAULT_CHECKERS.packed);
            const recorded = hashBytes(recordOfAlice().answer);
            const got: unknown[] = [];
            // (The failed reply carries the same bytes: what a failure holds is not read as a record.)
            for (const unanswered of [true, false]) {
                chain(true, undefined, {}, { listed: packedList, recorded, unanswered });
                const { supervisor, calls, pushed } = supervisorWith("alice");
                const ended = await supervisor.hostSubmit(BRIDGE, "alice", tx(deposit)).then(
                    () => "sent",
                    (e: Error) => e.message,
                );
                got.push([ended, txCalls(calls).length > 0, pushed.length]);
            }
            expect(got).toEqual([[expect.stringMatching(/the account's record could not be read/), false, 0], ["sent", true, 1]]);
        });

        it("NO KEPT ID, NO SECOND SIGNATURE: a transaction the node refuses because the code its evidence named is gone or has changed is shown as refused, and is not made again", async () => {
            chain();
            let finishes = 0;
            // (The signer's own error for a push the node refused, as the glue throws it; the sentence stands for the node's.)
            const refusedByNode = () => Object.assign(new Error("ComponentError"), { payload: { code: 0, message: "the code a claim of this transaction names is not held by any account", producer: { service: "transact", plugin: "admin" } } });
            const { supervisor, pushed } = supervisorWith("alice", -1, (added, push) => {
                finishes++;
                push(added);
                throw refusedByNode();
            });
            const ended = await supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence: [piece()] })).then(
                () => "sent",
                (e: Error) => e.message,
            );
            expect([ended, finishes, pushed.length]).toEqual(["chain: the code a claim of this transaction names is not held by any account", 1, 1]);
        });

        it("AN ACCOUNT THAT HOLDS NO CODE A CLAIM COULD NAME, OR WHOSE CODE CANNOT BE READ: refused in the reader's words before anything is started", async () => {
            const refused = async (codes: Record<string, CodeRow | null>, why: RegExp) => {
                chain(true, undefined, {}, { codes });
                const { supervisor, calls, pushed } = supervisorWith("alice");
                await expect(supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence: [piece()] }))).rejects.toThrow(why);
                expect([txCalls(calls), pushed]).toEqual([[], []]);
            };
            await refused({ bridgev: null }, /evidence: bridgev holds no code$/);
            await refused({ bridgev: { ...codeRow("bridgev"), vmType: 1 } }, /evidence: the code of bridgev is of a kind \(1\) that checks no claim$/);
            await refused({ bridgev: { ...codeRow("bridgev"), codeHash: "no hash" } }, /evidence: the code of bridgev could not be read$/);
        });

        it("what leaves is compared with what was checked, claim for claim and proof for proof: anything else is not sent", async () => {
            chain();
            const evidence = [piece("bridgev", Uint8Array.of(1), Uint8Array.of(2, 3)), piece("bridge", Uint8Array.of(4, 5), Uint8Array.of(6))];
            const other: Carried = { claim: { verifier: codeOf("bridgev"), data: Uint8Array.of(8) }, proof: Uint8Array.of(8) };
            const cases: [string, (carried: Carried[]) => Carried[]][] = [
                ["none of it", () => []],
                ["one missing", (c) => [c[0]]],
                ["one more", (c) => [...c, other]],
                ["reordered", (c) => [c[1], c[0]]],
                ["another proof", (c) => [{ ...c[0], proof: Uint8Array.of(2, 4) }, c[1]]],
                ["another claim", (c) => [{ ...c[0], claim: { ...c[0].claim, data: Uint8Array.of(0) } }, c[1]]],
                ["another verify service", (c) => [{ ...c[0], claim: { ...c[0].claim, verifier: codeOf("tokens") } }, c[1]]],
                ["a hash that differs from the checked one in its last byte only", (c) => [{ ...c[0], claim: { ...c[0].claim, verifier: Uint8Array.of(...c[0].claim.verifier.subarray(0, 31), c[0].claim.verifier[31]! ^ 1) } }, c[1]]],
                // (What a signer writes that was handed the account's NAME and packed its number: not the hash that was checked.)
                ["the verify service's own account number where the hash of its code was checked", (c) => [{ ...c[0], claim: { ...c[0].claim, verifier: numberInAHash(n("bridgev")) } }, c[1]]],
            ];
            for (const [what, change] of cases) {
                const { supervisor, pushed } = supervisorWith("alice", -1, (added, push, carried) => push(added, change(carried)));
                await expect(supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence })), what).rejects.toThrow(/not the one that was checked/);
                expect(pushed, what).toEqual([]);
            }
            // And a transaction that was checked with NO evidence does not leave with a claim somebody added.
            const { supervisor, pushed } = supervisorWith("alice", -1, (added, push) => push(added, [other]));
            await expect(supervisor.hostSubmit(BRIDGE, "alice", tx(deposit))).rejects.toThrow(/not the one that was checked/);
            expect(pushed).toEqual([]);
        });

        it("is refused before anything is started: a verify service the chain does not list for the app, a key verifier, a chain that cannot be asked, bounds, and under a standing permission", async () => {
            chain();
            const refused = async (words: Parameters<typeof tx>[1], why: RegExp, actions = deposit) => {
                const { supervisor, calls, pushed } = supervisorWith("alice");
                await expect(supervisor.hostSubmit(BRIDGE, "alice", tx(actions, words))).rejects.toThrow(why);
                expect(txCalls(calls)).toEqual([]);
                expect(pushed).toEqual([]);
            };
            // Listed with the app by a package of ANOTHER owner's: not the app's.
            await refused({ evidence: [piece("evilv")] }, /evilv is not a verify service of bridge's/);
            await refused({ evidence: [piece("tokens")] }, /tokens is not a verify service of bridge's/);
            await refused({ evidence: [piece("verify-k1")] }, /a key verifier checks signatures, not evidence/);
            await refused({ evidence: [piece("bridgev", new Uint8Array(0))] }, /a claim is 1 to 64 bytes/);
            await refused({ evidence: Array.from({ length: 9 }, () => piece()) }, /at most 8 pieces/);
            // Under a standing permission (its app entered): still no evidence.
            sealed.users = { tokens: "alice" };
            await refused({ evidence: [piece()], under: "tokens" }, /not signed under a standing permission/, [action("tokens", "transfer")]);
            // A proof the legacy key store's plugin does not take, though the contract allows it.
            await refused({ evidence: [piece("bridgev", Uint8Array.of(1), new Uint8Array(262145))] }, /^host: evidence: a proof of 262145 bytes is more than this browser's key store signs with \(262144\)/);
            // THE TOTAL-SIZE MISMATCH: four proofs of 262,144 bytes pass every bound of the contract (1 MiB of proofs) and are
            // four bytes of claims over what the signer takes (claims AND proofs, 1,048,576): the host's refusal, before start-tx.
            const four = [1, 2, 3, 4].map((i) => piece("bridgev", Uint8Array.of(i), new Uint8Array(262144)));
            await refused({ evidence: four }, /^host: evidence: claims and proofs of 1048580 bytes together are more than this browser's key store signs with \(1048576\)/);
            // The chain cannot be asked: no list is not "the app alone".
            chain(false);
            await refused({ evidence: [piece("bridge")] }, /could not be asked which verify services are bridge's/);
        });

        it("exactly the signer's bound is signed: three proofs of 262,144 bytes and a fourth that fills what is left", async () => {
            chain();
            const { supervisor, pushed, calls } = supervisorWith("alice");
            const evidence = [1, 2, 3].map((i) => piece("bridgev", Uint8Array.of(i), new Uint8Array(262144)));
            evidence.push(piece("bridgev", Uint8Array.of(4), new Uint8Array(262144 - 4)));
            await supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence }));
            expect(pushed).toHaveLength(1);
            expect(calls.filter((c) => c.method === "add-evidence")).toHaveLength(4);
        });

        it("COPY, THEN CHECK, THEN AWAIT: what the caller changes while the chain's list is read is neither measured nor added; the checked copies are", async () => {
            // The evidence is small and of a listed verify service when hostSubmit is called. While the list is
            // being read (the await in the check) the caller swaps the verify service, the bytes, and makes the proof huge.
            const evidence = [piece("bridgev", Uint8Array.of(1), Uint8Array.of(2, 3))];
            const submitted = tx(deposit, { evidence });
            let changed = false;
            chain(true, () => {
                if (changed) return;
                changed = true;
                evidence[0].verifyService = accountNumberFromString("evilv");
                evidence[0].claim[0] = 0xff;
                evidence[0].proof = new Uint8Array(300000);
                evidence.push(piece("verify-k1"));
            });
            const { supervisor, calls, pushed } = supervisorWith("alice");
            await supervisor.hostSubmit(BRIDGE, "alice", submitted);
            expect(changed).toBe(true);
            expect(calls.filter((c) => c.method === "add-evidence").map((c) => c.params)).toEqual([[handed("bridgev", Uint8Array.of(1)), Uint8Array.of(2, 3)]]);
            const { transaction, proofs } = signedOf(pushed[0]);
            expect(claimsOf(transaction).slice(1)).toEqual([{ verifier: codeOf("bridgev"), data: Uint8Array.of(1) }]);
            expect(proofs.slice(1)).toEqual([Uint8Array.of(2, 3)]);
        });

        it("AN ACCOUNT THAT SIGNS WITH NO KEY (auth-any) sends no evidence: it would stand at claim 0; without evidence it is signed as before", async () => {
            chain();
            // The legacy path for such an account: no claim of its own, no signature; the evidence alone.
            const noKey = (added: Added[], _push: unknown, carried: Carried[], tools: Tools) => tools.send(signedTransaction(added, carried, null));
            const withEvidence = supervisorWith("alice", -1, noKey);
            await expect(withEvidence.supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence: [piece()] }))).rejects.toThrow(
                /^host: the transaction about to be sent is not the one that was checked: evidence: this account signs with no key, .* sends no evidence through the host$/,
            );
            expect(withEvidence.pushed).toEqual([]);
            const without = supervisorWith("alice", -1, noKey);
            await without.supervisor.hostSubmit(BRIDGE, "alice", tx(deposit));
            expect(without.pushed).toHaveLength(1);
            expect(claimsOf(signedOf(without.pushed[0]).transaction)).toEqual([]);
        });

        it("a transaction with no evidence asks the chain nothing about verify services", async () => {
            const asked = chain();
            const { supervisor, pushed } = supervisorWith("alice");
            await supervisor.hostSubmit(BRIDGE, "alice", tx(deposit));
            expect(pushed).toHaveLength(1);
            expect(asked).toEqual([]);
        });
    });

    it("THE LEADING CLAIM IS THE KEY THE KEY STORE SIGNED WITH, and the first proof the signature it made (both pass this frame's own `sign`)", async () => {
        const one = [action("tokens")];
        const refused = async (finish: Parameters<typeof supervisorWith>[2], why: RegExp) => {
            const { supervisor, pushed } = supervisorWith("alice", -1, finish);
            await expect(supervisor.hostSubmit(ORIGIN, "alice", tx(one))).rejects.toThrow(why);
            expect(pushed).toEqual([]);
        };
        // The key store signed with one key and the claim names another (same verifier; any bytes will not do).
        await refused((added, _p, _c, { sign, send }) => send(signedTransaction(added, [], OTHER_KEY, sign())), /^host: .*its key claim is not the key the key store signed with$/);
        await refused((added, _p, _c, { sign, send }) => send(signedTransaction(added, [], KEY, sign(OTHER_KEY))), /its key claim is not the key the key store signed with$/);
        // The claim is the key that signed, and the proof is not the signature that was made.
        await refused((added, _p, _c, { sign, send }) => (sign(), send(signedTransaction(added, [], KEY, new Uint8Array([7, 8])))), /its first proof is not the signature the key store made$/);
        // A key claim and a proof, and the key store was never asked; or it was asked twice.
        await refused((added, _p, _c, { send }) => send(signedTransaction(added, [])), /the key store made 0 signature\(s\) for it, and its own claims are 1$/);
        await refused((added, _p, _c, { sign, send }) => (sign(), send(signedTransaction(added, [], KEY, sign()))), /the key store made 2 signature\(s\) for it, and its own claims are 1$/);
        // And each transaction has its own record: after a refused one, the next is signed and sent as ever.
        const again = supervisorWith("alice");
        await again.supervisor.hostSubmit(ORIGIN, "alice", tx(one));
        await again.supervisor.hostSubmit(ORIGIN, "alice", tx(one));
        expect(again.pushed).toHaveLength(2);
    });

    it("AN ACCOUNT THAT SIGNS ANOTHER WAY cannot use the host, and is TOLD SO: a claim that is not a key's, or more than one claim of its own", async () => {
        const one = [action("tokens")];
        // Its auth plugin answers a claim that names the code of a verify service that is not a key verifier (a passkey's, say).
        const other = supervisorWith("alice", -1, (added, _p, _c, { sign, send }) => send(signedTransaction(added, [], KEY, sign(), NOT_A_KEYS)));
        await expect(other.supervisor.hostSubmit(ORIGIN, "alice", tx(one))).rejects.toThrow(
            /^host: the transaction about to be sent is not the one that was checked: this account signs with a claim that is not a key's .*; the host signs for an account that signs with ONE key \(auth-sig, auth-recover\) or with none \(auth-any\), so this account cannot use an app's client plugin here$/,
        );
        expect(other.pushed).toEqual([]);
        // Two claims of its own (two keys; or a legacy plugin's add-signature beside the key's).
        const two = supervisorWith("alice", -1, (added, _p, _c, { sign, send }) => {
            const extra: Carried = { claim: { verifier: KEY_CHECKER, data: THIRD_KEY }, proof: sign(THIRD_KEY) };
            send(signedTransaction(added, [extra], KEY, sign()));
        });
        await expect(two.supervisor.hostSubmit(ORIGIN, "alice", tx(one))).rejects.toThrow(/this account signs with 2 claims of its own; the host signs for an account that signs with ONE key/);
        expect(two.pushed).toEqual([]);
    });

    it("SUBJECTIVE DATA beside the checked transaction is not sent, though the transaction and its proofs are the checked ones", async () => {
        const psio = await import("../../../../../external/psio/js/src/index");
        const Written = psio.record("SignedTransaction", { transaction: psio.bytes, proofs: psio.list(psio.bytes), subjectiveData: psio.optional(psio.list(psio.bytes)) });
        const { supervisor, pushed } = supervisorWith("alice", -1, (added, _p, _c, { sign, send }) => {
            const { transaction, proofs } = signedOf(signedTransaction(added, [], KEY, sign()));
            send(Written.encodeChecked({ transaction, proofs, subjectiveData: [Uint8Array.of(1)] }));
        });
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(/^host: the transaction about to be sent is not the one that was checked: a signed transaction with subjective data$/);
        expect(pushed).toEqual([]);
    });

    it("EXACTLY ONE PUSH MUST BE SEEN: a legacy plugin that sends nothing, or sends by another path, has not sent the checked transaction", async () => {
        // finish-tx returns as if all went well, and nothing was pushed.
        const silent = supervisorWith("alice", -1, () => undefined);
        await expect(silent.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(/not sent through the checked door/);
        expect(silent.pushed).toEqual([]);
        // The transaction is sent to a path the door does not look at.
        const elsewhere: string[] = [];
        const other = supervisorWith("alice", -1, (added) => {
            const body = signedTransaction(added);
            for (const uri of ["https://transact.psibase.localhost/push_transaction/", "https://transact.psibase.localhost/native/push_boot", "/graphql"]) {
                other.supervisor.checkOutgoing({ uri, method: "POST", headers: [], body: { tag: "bytes", val: body } });
                elsewhere.push(uri);
            }
        });
        await expect(other.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(/not sent through the checked door/);
        expect(elsewhere).toHaveLength(3);
        // A push that the door refused, and a plugin that swallowed the refusal and answered success.
        const swallowed = supervisorWith("alice", -1, (added, push) => {
            try {
                push([...added, { sender: "alice", service: "tokens", method: "transfer", data: new Uint8Array([9]) }]);
            } catch {
                // as a plugin that ignores the failure of its request would
            }
        });
        await expect(swallowed.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(/not sent through the checked door/);
        expect(swallowed.pushed).toEqual([]);
        // And the guard is gone after each.
        for (const made of [silent, other, swallowed]) expect((made.supervisor as unknown as { hostTx: unknown }).hostTx).toBeUndefined();
    });

    it("the door costs nothing and changes nothing with no host transaction open: the request is not read", () => {
        const { supervisor } = supervisorWith("alice");
        // A request whose every property throws when read: a legacy plugin's request passes untouched.
        const untouchable = new Proxy(
            {},
            {
                get: () => {
                    throw new Error("the request was read");
                },
                has: () => {
                    throw new Error("the request was inspected");
                },
            },
        );
        expect(() => supervisor.checkOutgoing(untouchable as never)).not.toThrow();
        expect(supervisor.checkOutgoing(untouchable as never)).toBeUndefined();
    });

    it("RACE: two transactions asked for without waiting are two transactions: the second's actions never enter the first's", async () => {
        // The legacy plugin records the action list it holds at finish-tx, for each finish-tx.
        const finished: string[][] = [];
        const { supervisor, pushed, calls } = supervisorWith("alice", -1, (added, push) => {
            finished.push(added.map((a) => `${a.service}.${a.method}`));
            push(added);
        });
        const first = supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "a1"), action("tokens", "a2")]));
        const second = supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "b1"), action("tokens", "b2"), action("tokens", "b3")]));
        await Promise.all([first, second]);
        expect(finished).toEqual([
            ["tokens.a1", "tokens.a2"],
            ["tokens.b1", "tokens.b2", "tokens.b3"],
        ]);
        expect(pushed.map((p) => actionsOf(transactionOfSigned(p)).length)).toEqual([2, 3]);
        // One after the other, whole: start, its adds, finish; then the next.
        expect(txCalls(calls)).toEqual([
            "start-tx", ADD, ADD, "finish-tx",
            "start-tx", ADD, ADD, ADD, "finish-tx",
        ]);
        // The same when the first is refused where it is pushed: the second is still its own, whole.
        finished.length = 0;
        const mixed = supervisorWith("alice", -1, (added, _push, _carried, { sign, send }) => {
            // The first transaction (the one of `a1`) is pushed with an action more than was added.
            const packed = transactionFor(added[0].method === "a1" ? [...added, { sender: "alice", service: "tokens", method: "extra", data: new Uint8Array([9]) }] : added);
            // (The key store signs what will be pushed; the round its question cuts off is made again, and the list is recorded in the round that pushes.)
            const signature = sign(KEY, packed);
            finished.push(added.map((a) => `${a.service}.${a.method}`));
            send(packSignedTransaction(packed, [signature]));
        });
        const refused = mixed.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "a1")]));
        const sent = mixed.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "b1"), action("tokens", "b2")]));
        await expect(refused).rejects.toThrow(/not the one that was checked/);
        await sent;
        expect(finished).toEqual([["tokens.a1"], ["tokens.b1", "tokens.b2"]]);
        expect(mixed.pushed.map((p) => actionsOf(transactionOfSigned(p)).map((a) => a.data.length))).toEqual([[3, 3]]);
    });

    it("A HOST TRANSACTION WAITS FOR ITS BLOCK: its one checked push is sent with `wait_for=block`, the body untouched; another level is refused; a legacy push is not touched", async () => {
        const { supervisor, pushed } = supervisorWith("alice");
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        expect(node.sentTo).toEqual([`${PUSH}?wait_for=block`]);
        expect(node.sentBody).toBe(pushed[0]);
        // The plugin's own address already asks for the block, or carries another query: kept, and asked once.
        node.sentTo = [];
        node.uri = `${PUSH}?wait_for=block`;
        await supervisorWith("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        node.uri = `${PUSH}?trace=1`;
        await supervisorWith("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        expect(node.sentTo).toEqual([`${PUSH}?wait_for=block`, `${PUSH}?trace=1&wait_for=block`]);
        // It asks for another level (the removed `applied` among them): refused, not rewritten, and nothing is sent.
        for (const wait of ["final", "", "applied", "speculative", "none"]) {
            node.sentTo = [];
            node.uri = `${PUSH}?wait_for=${wait}`;
            const refused = supervisorWith("alice");
            await expect(refused.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])), wait).rejects.toThrow(/waits for its block/);
            expect(refused.pushed, wait).toEqual([]);
        }
        // With no host transaction open the request is not touched at all.
        const legacy = { uri: PUSH, method: "POST", headers: [], body: { tag: "bytes", val: new Uint8Array([1]) } };
        supervisor.checkOutgoing(legacy);
        expect(legacy.uri).toBe(PUSH);
    });

    it("THE BLOCK the transaction is in is the node's own word, `block` of the push's reply at the level block or final, or it is not said: never a header, never the reply's stamp", async () => {
        const sent = async () => supervisorWith("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        const id = "ab".repeat(32);
        // A stamp below or above the block changes nothing: the body says the block.
        node.headers = [{ key: "psibase-block", value: "55" }];
        node.reply = { level: "block", outcome: "ok", id, block: { number: 61, id } };
        expect(await sent()).toEqual({ block: 61, floor: 61 });
        node.headers = [{ key: "psibase-block", value: "60" }];
        node.reply = { level: "final", outcome: "ok", id, block: { number: 58, id } };
        expect(await sent()).toEqual({ block: 58, floor: 58 });
        // What is not a block's number is not one.
        for (const number of ["", "61", -1, 1.5, 0, 99999999999, null]) {
            node.reply = { level: "block", outcome: "ok", id, block: { number, id } };
            expect(await sent(), String(number)).toEqual({ block: 0, floor: 0 });
        }
        // A trial that passed is not a block, whatever it carries; nor is an outcome that is not ok.
        node.reply = { level: "speculative", outcome: "ok", id, head: { number: 70, id }, block: { number: 71, id } };
        expect(await sent()).toEqual({ block: 0, floor: 0 });
        node.reply = { level: "none", outcome: "ok", id };
        expect(await sent()).toEqual({ block: 0, floor: 0 });
        for (const outcome of ["trial_failed", "failed", "expired"]) {
            node.reply = { level: "block", outcome, id, block: { number: 72, id }, error: "no" };
            expect(await sent(), outcome).toEqual({ block: 0, floor: 0 });
        }
        // The header that used to say it is not read.
        node.reply = undefined;
        node.headers = [{ key: "Psibase-In-Block", value: "61" }, { key: "psibase-block", value: "55" }];
        expect(await sent()).toEqual({ block: 0, floor: 0 });
        // With no host transaction open the answer is not read at all.
        const { supervisor } = supervisorWith("alice");
        const untouchable = new Proxy({}, { get: () => { throw new Error("read"); } });
        expect(() => supervisor.pushAnswered(untouchable as never, untouchable as never)).not.toThrow();
    });

    it("WHAT THE TRANSACTION'S ACTIONS ANSWERED is read from the same reply, with the block they are of: every action's, in the transaction's order, or it is not said", async () => {
        const two = async () => supervisorWith("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens"), action("tokens", "burn")]));
        const id = "ab".repeat(32);
        // (Made by hand, as host/answers.test.ts makes them: the root of a trace is nobody's call of `transact`, and
        // returns the packed list of what each action of the transaction returned. No node answered this.)
        const root = (...entries: Uint8Array[]) => ({
            action: { sender: "", service: "transact", method: "", rawData: "" },
            rawRetval: Array.from(psio.list(psio.bytes).encodeChecked(entries), (b) => b.toString(16).padStart(2, "0")).join(""),
            innerTraces: [],
            totalTime: 1500,
            error: null,
        });
        const inBlock = (number: unknown, ...entries: Uint8Array[]) => ({ level: "block", outcome: "ok", id, block: { number, id }, trace: { actionTraces: [root(...entries)], error: null, cause: null } });
        const [seven, nothing] = [Uint8Array.of(7, 0, 0, 0), new Uint8Array(0)];
        node.reply = inBlock(61, seven, nothing);
        expect(await two()).toEqual({ block: 61, floor: 61, answers: [seven, nothing] });
        // A list that is not as long as the transaction that was pushed: the block is said, the answers are not.
        node.reply = inBlock(61, seven);
        expect(await two()).toEqual({ block: 61, floor: 61 });
        // A reply that names no block says no answers either: an answer is of the execution in the block the receipt names.
        node.reply = inBlock("61", seven, nothing);
        expect(await two()).toEqual({ block: 0, floor: 0 });
    });

    it("A REPLY THAT NAMES NO BLOCK: the receipt names none and the session has no floor from it: not the reply's stamp, not the stamp + 1", async () => {
        node.headers = [{ key: "psibase-block", value: "60" }, { key: "Psibase-Block-Id", value: "ab".repeat(32) }];
        expect(await supervisorWith("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).toEqual({ block: 0, floor: 0 });
        node.reply = "not a reply";
        expect(await supervisorWith("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).toEqual({ block: 0, floor: 0 });
    });

    it("refuses when the app is entered as another account, or as nobody", async () => {
        for (const current of ["bob", null]) {
            const { supervisor, calls } = supervisorWith(current);
            await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(/not-signed-in/);
            expect(txCalls(calls)).toEqual([]);
        }
    });

    it("abandons the transaction when an add throws mid-list: nothing is finished, and what was added is emptied", async () => {
        const { supervisor, calls } = supervisorWith("alice", 1);
        await expect(
            supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "a"), action("tokens", "b"), action("tokens", "c")])),
        ).rejects.toThrow(/could not be added/);
        // start, the first add, the second add (throws), then start again to empty it. Never finish.
        expect(txCalls(calls)).toEqual(["start-tx", ADD, ADD, "start-tx"]);
        // The next transaction is its own.
        calls.length = 0;
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "d")]));
        expect(txCalls(calls)).toEqual(["start-tx", ADD, "finish-tx"]);
    });

    it("refuses a caller that names another origin than the frame's page, where the browser says the page", async () => {
        const { supervisor, calls } = supervisorWith("alice");
        Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: ["http://symbol.psibase.localhost:8080"] });
        try {
            await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(/not from this frame's page/);
            expect(calls).toEqual([]);
        } finally {
            Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: undefined });
        }
    });
});

// ---------------------------------------------------------------- the vault
//
// On this branch the transaction's signature is the vault's: `finish-tx`
// asks the key store (`Supervisor.sign`), which cuts the call off; the vault
// is asked by message, with the lock released, and the transaction is made
// again with the signature there for it. What the first group holds must
// hold across those rounds.

// A secp256k1 public key (DER SubjectPublicKeyInfo, compressed point) and a digest.
const PUBLIC_KEY = KEY;
const DIGEST = new Uint8Array(32).fill(7);
const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const SIGNED = { ok: true, value: { signature: new Uint8Array(64).fill(0xab) } };

/**
 * A supervisor whose `finish-tx` has the transaction signed by the key
 * store before it pushes it, as `transact` does. `tamper`: what the legacy
 * path pushes instead of what was added.
 */
const signingSupervisor = (user: string | null, tamper?: (added: Added[]) => Added[]) => {
    const signatures: string[] = [];
    const made = supervisorWith(user, -1, (added, _push, carried, { sign, send }) => {
        const packed = transactionFor(tamper ? tamper(added) : added, carried, PUBLIC_KEY);
        const signature = sign(PUBLIC_KEY, packed);
        signatures.push(hex(signature));
        send(packSignedTransaction(packed, [signature, ...carried.map((e) => e.proof)]));
    }, true);
    return { ...made, signatures };
};
/** getJson answers from a plugin's description: a stand-in, so that no real plugin file is fetched or read. */
const describedPlugins = (supervisor: Supervisor) =>
    vi
        .spyOn((supervisor as unknown as { plugins: { getPlugin: (id: unknown) => unknown } }).plugins, "getPlugin")
        .mockImplementation(() => ({ new: false, plugin: { getJson: () => ({}) } }));
/** A promise and the function that settles it. */
const deferred = <T>() => {
    let resolve!: (value: T) => void;
    const promise = new Promise<T>((r) => (resolve = r));
    return { promise, resolve };
};
const settled = async (p: Promise<unknown>) => {
    let done = false;
    void p.then(
        () => (done = true),
        () => (done = true),
    );
    for (let i = 0; i < 20; ++i) await Promise.resolve();
    await new Promise((r) => setTimeout(r, 0));
    return done;
};

describe("Supervisor.hostSubmit, signed by the vault", () => {
    beforeEach(() => {
        vi.clearAllMocks();
        sealed.users = {};
    });
    afterEach(() => vi.restoreAllMocks());

    it("asks the vault once, through its frame, and adds the same actions again with the signature there: one push, the checked one", async () => {
        const { supervisor, calls, pushed, signatures } = signingSupervisor("alice");
        vault.request.mockResolvedValue(SIGNED);
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "transfer"), action("tokens", "burn")]));
        expect(vault.request).toHaveBeenCalledTimes(1);
        // (What it is asked to sign: the hash for the head's block and the transaction that then left. THE DIGEST AND
        // THE KEY ARE BYTES in what the vault's frame is handed: their hex in their place is another request.)
        expect(vault.request).toHaveBeenCalledWith("host", "host", { op: "ks/sign", digest: signsFor(transactionOfSigned(pushed[0])), publicKey: PUBLIC_KEY });
        // Cut off at the signature, then made again from the start and finished.
        expect(txCalls(calls)).toEqual([
            "start-tx",
            ADD,
            ADD,
            "finish-tx",
            "start-tx",
            ADD,
            ADD,
            "finish-tx",
        ]);
        expect(signatures).toEqual(["ab".repeat(64)]);
        expect(pushed).toHaveLength(1);
        expect(actionsOf(transactionOfSigned(pushed[0])).map((a) => a.method)).toEqual([methodNumber("transfer"), methodNumber("burn")]);
        expect(addsOf(calls).every((a) => a.service === "tokens")).toBe(true);
        expect(vault.signIn).not.toHaveBeenCalled();
    });

    it("THE CHECK IS MADE IN EVERY ROUND, on the same transaction, and each round adds from it only: changing what was handed over afterwards changes nothing", async () => {
        const { supervisor, calls } = signingSupervisor("alice");
        const check = vi.spyOn(supervisor as unknown as { checkHostSubmit: (...a: unknown[]) => Promise<unknown> }, "checkHostSubmit");
        const answer = deferred<typeof SIGNED>();
        vault.request.mockReturnValue(answer.promise);
        const handed = tx([action("tokens", "transfer")]);
        const submit = supervisor.hostSubmit(ORIGIN, "alice", handed);
        await vi.waitFor(() => expect(vault.request).toHaveBeenCalledTimes(1));
        // The caller changes its own object while the vault is asked.
        handed.actions.push(byNumber(action("tokens", "burn")));
        handed.actions[0].method = methodNumber("freeze");
        handed.actions[0].data[0] = 99;
        answer.resolve(SIGNED);
        await submit;
        expect(check).toHaveBeenCalledTimes(2);
        expect(check.mock.calls[0][2]).toBe(check.mock.calls[1][2]);
        expect(Object.isFrozen(check.mock.calls[0][2])).toBe(true);
        const adds = addsOf(calls);
        expect(adds.map((a) => a.method)).toEqual(["transfer", "transfer"]);
        expect(adds.every((a) => a.data[0] === 1)).toBe(true);
    });

    it("THE DOOR STAYS ARMED ACROSS ROUNDS: what a round added that the check did not see is not pushed, though the vault signed for it", async () => {
        const extra = { sender: "alice", ...action("tokens", "burn") };
        const { supervisor, pushed, signatures } = signingSupervisor("alice", (added) => [...added, extra]);
        vault.request.mockResolvedValue(SIGNED);
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(/not the one that was checked/);
        // The vault did sign (a digest is all it is shown): the signature went nowhere.
        expect(signatures).toEqual(["ab".repeat(64)]);
        expect(pushed).toEqual([]);
    });

    it("THE STATE IS ONE FOR THE WHOLE SUBMIT: while the vault is asked a push is still compared; afterwards the state is gone", async () => {
        const { supervisor } = signingSupervisor("alice");
        const answer = deferred<typeof SIGNED>();
        vault.request.mockReturnValue(answer.promise);
        const submit = supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        await vi.waitFor(() => expect(vault.request).toHaveBeenCalledTimes(1));
        const state = () => (supervisor as unknown as { hostTx?: { seen: number; passed: number } }).hostTx;
        expect(state()).toMatchObject({ seen: 0, passed: 0 });
        // A push that is not the checked transaction, while the vault is asked: refused at the door.
        const other = signedTransaction([{ sender: "alice", ...action("tokens", "burn") }]);
        expect(() =>
            supervisor.checkOutgoing({ uri: "https://transact.psibase.localhost/push_transaction", method: "POST", headers: [], body: { tag: "bytes", val: other } }),
        ).toThrow(/not the one that was checked/);
        answer.resolve(SIGNED);
        // That refused push was seen: the submit does not end as if one transaction had passed.
        await expect(submit).rejects.toThrow(/one transaction is sent|not sent through the checked door/);
        expect(state()).toBeUndefined();
    });

    it("QUEUE: with a submit waiting on the vault, a legacy call and a second submit that are issued run only after the first has finished", async () => {
        const { supervisor, calls, pushed } = signingSupervisor("alice");
        const first = deferred<typeof SIGNED>();
        vault.request.mockReturnValueOnce(first.promise).mockResolvedValue(SIGNED);
        const order: string[] = [];
        // (The answers to the page are not what is looked at here.)
        vi.spyOn(supervisor as unknown as { replyToParent: () => void }, "replyToParent").mockImplementation(() => undefined);
        // A legacy page's call: what `entry` runs when its turn comes.
        vi.spyOn(supervisor as unknown as { lockedEntry: () => Promise<void> }, "lockedEntry").mockImplementation(async () => {
            order.push("legacy call runs");
        });
        const one = supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "a")])).then(() => order.push("first submit done"));
        await vi.waitFor(() => expect(vault.request).toHaveBeenCalledTimes(1));
        // The first submit is between its rounds: the lock is released, the vault has not answered.
        const before = calls.length;
        const legacy = supervisor.entry(ORIGIN, "id-1", { service: "tokens", plugin: "plugin", intf: "queries", method: "issuedTokens", params: [] });
        const two = supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "b")])).then(() => order.push("second submit done"));
        const preload = supervisor.preloadPlugins(ORIGIN, "id-2", [{ service: "tokens", plugin: "plugin" }]).then(() => order.push("preload done"));
        describedPlugins(supervisor);
        const json = supervisor.getJson(ORIGIN, "id-3", { service: "tokens", plugin: "plugin" }).then(() => order.push("getJson done"));
        expect(await settled(legacy)).toBe(false);
        expect(await settled(two)).toBe(false);
        expect(await settled(preload)).toBe(false);
        expect(await settled(json)).toBe(false);
        // Nothing of theirs has reached a plugin, and nothing was pushed.
        expect(order).toEqual([]);
        expect(calls.length).toBe(before);
        expect(pushed).toEqual([]);
        first.resolve(SIGNED);
        await Promise.all([one, legacy, two, preload, json]);
        expect(order).toEqual(["first submit done", "legacy call runs", "second submit done", "preload done", "getJson done"]);
        // Two transactions, each its own, in the order they were asked for.
        expect(pushed.map((p) => actionsOf(transactionOfSigned(p)).map((a) => a.method))).toEqual([[methodNumber("a")], [methodNumber("b")]]);
    });

    it("NO QUEUE WITHOUT A HOST TRANSACTION: a preload issued while a legacy call runs is not held behind it (as before)", async () => {
        const { supervisor } = signingSupervisor("alice");
        vi.spyOn(supervisor as unknown as { replyToParent: () => void }, "replyToParent").mockImplementation(() => undefined);
        const running = deferred<void>();
        vi.spyOn(supervisor as unknown as { lockedEntry: () => Promise<void> }, "lockedEntry").mockImplementation(() => running.promise);
        const legacy = supervisor.entry(ORIGIN, "id-1", { service: "tokens", plugin: "plugin", intf: "queries", method: "issuedTokens", params: [] });
        expect(await settled(legacy)).toBe(false);
        expect((supervisor as unknown as { hostTx?: unknown }).hostTx).toBeUndefined();
        const preload = supervisor.preloadPlugins(ORIGIN, "id-2", [{ service: "tokens", plugin: "plugin" }]);
        describedPlugins(supervisor);
        const json = supervisor.getJson(ORIGIN, "id-3", { service: "tokens", plugin: "plugin" });
        // Both are over while the legacy call is still running.
        expect(await settled(preload)).toBe(true);
        expect(await settled(json)).toBe(true);
        expect(await settled(legacy)).toBe(false);
        running.resolve();
        await legacy;
    });

    it("QUEUE: the same when the first submit FAILS at the vault: what waited runs after it, and is not harmed by it", async () => {
        const { supervisor, pushed } = signingSupervisor("alice");
        const first = deferred<{ ok: false; code: string; message: string }>();
        vault.request.mockReturnValueOnce(first.promise).mockResolvedValue(SIGNED);
        const one = supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "a")]));
        const failed = expect(one).rejects.toThrow(/^host: the vault could not be reached/);
        await vi.waitFor(() => expect(vault.request).toHaveBeenCalledTimes(1));
        const two = supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "b")]));
        expect(await settled(two)).toBe(false);
        first.resolve({ ok: false, code: "failed", message: "the vault could not be reached" });
        await failed;
        await two;
        expect(pushed.map((p) => actionsOf(transactionOfSigned(p)).map((a) => a.method))).toEqual([[methodNumber("b")]]);
    });

    it("keeps every refusal ahead of the vault: nothing is asked of it for a transaction that is refused", async () => {
        const { supervisor } = signingSupervisor("alice");
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("symbol")]))).rejects.toThrow(/another service/);
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([]))).rejects.toThrow(/no action/);
        await expect(supervisor.hostSubmit(ORIGIN, "bob", tx([action("tokens")]))).rejects.toThrow(/not-signed-in/);
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")], { confirm: true }))).rejects.toThrow(/^declined/);
        expect(vault.request).not.toHaveBeenCalled();
    });

    // THIS DEVICE CANNOT SIGN FOR THE ACCOUNT (gofractally/psibase#2905). The note for the sign-in page is left, the
    // failure's text for the plugin is as it was, and the failure carries a MARK that says which refusal it was
    // (host/failure.ts): the host that asked answers the page and tells the dock (host/host-key-needed.test.ts).
    // THIS FRAME ASKS NO PAGE ABOVE IT FOR A SIGN-IN: `requestSignIn` is not called from here.
    /** What a submit failed with: the failure itself. */
    const failureOf = (submit: Promise<unknown>) => submit.then(() => undefined, (e: Error) => e);

    it("a locked vault: the note is left, the failure says `locked` by its mark, and the page above is asked nothing", async () => {
        const { supervisor, pushed, signatures } = signingSupervisor("alice");
        vault.request.mockResolvedValue({ ok: false, code: "locked", detail: { account: "alice" } });
        const failed = await failureOf(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])));
        expect(failed?.message).toMatch(/^needs-user: alice's vault is locked/);
        expect(keyNeededOf(failed)).toEqual({ why: "locked" });
        expect(vault.noteLocked).toHaveBeenCalledWith("alice");
        expect(vault.signIn).not.toHaveBeenCalled();
        expect(signatures).toEqual([]);
        expect(pushed).toEqual([]);
    });

    it("no key for the account in this browser (none, or one from before its key was replaced elsewhere): the note is left, the failure says `no-key` by its mark, and the page above is asked nothing", async () => {
        const { supervisor, pushed, signatures } = signingSupervisor("alice");
        vault.request.mockResolvedValue({ ok: false, code: "no-key", detail: { publicKey: hex(PUBLIC_KEY) } });
        const failed = await failureOf(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])));
        expect(failed?.message).toMatch(/^needs-user: no key for alice .* Use your passkey to sign in to alice again/);
        expect(keyNeededOf(failed)).toEqual({ why: "no-key" });
        expect(vault.noteMissing).toHaveBeenCalledWith("alice");
        expect(vault.signIn).not.toHaveBeenCalled();
        expect(vault.noteLocked).not.toHaveBeenCalled();
        expect(signatures).toEqual([]);
        expect(pushed).toEqual([]);
    });

    it("no key, where the browser keeps the vault's frame apart under these pages: the vault's request for its own page goes WITH THE MARK, and only where the vault said it is kept apart", async () => {
        const { supervisor } = signingSupervisor("alice");
        vault.request.mockResolvedValue({ ok: false, code: "no-key", detail: { publicKey: hex(PUBLIC_KEY), partition: true, request: "rq.A_b~c-9" } });
        expect(keyNeededOf(await failureOf(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))))).toEqual({ why: "no-key", enter: "rq.A_b~c-9" });
        // (A request beside an answer that does not say the frame is kept apart is not the vault's to pass on.)
        vault.request.mockResolvedValue({ ok: false, code: "no-key", detail: { publicKey: hex(PUBLIC_KEY), request: "rq.A_b~c-9" } });
        expect(keyNeededOf(await failureOf(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))))).toEqual({ why: "no-key" });
        // (And a refusal of the vault that is neither carries no mark.)
        vault.request.mockResolvedValue({ ok: false, code: "failed", message: "the vault could not be reached" });
        expect(keyNeededOf(await failureOf(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))))).toBeUndefined();
        expect(vault.signIn).not.toHaveBeenCalled();
    });

    it("A REFUSED SUBMIT POSTS NOTHING TO THE PARENT WINDOW, locked or with no key: the vault's request for its own page is not handed to whatever page frames this one", async () => {
        // (Here the frame HAS a page above it, and the function that would ask that page is the real one.)
        const actual = await vi.importActual<typeof import("./guest-session")>("./guest-session");
        const posted = vi.fn();
        const was = Object.getOwnPropertyDescriptor(window, "parent");
        Object.defineProperty(window, "parent", { configurable: true, value: { postMessage: posted } });
        vault.signIn.mockImplementation(actual.requestSignIn);
        try {
            const { supervisor } = signingSupervisor("alice");
            for (const answer of [
                { ok: false, code: "locked", detail: { account: "alice" } },
                { ok: false, code: "no-key", detail: { publicKey: hex(PUBLIC_KEY), partition: true, request: "rq.A_b~c-9" } },
            ]) {
                vault.request.mockResolvedValue(answer);
                expect(keyNeededOf(await failureOf(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))))?.why).toBe(answer.code);
                expect(posted.mock.calls, answer.code).toEqual([]);
            }
            // (The stand-in hears what IS posted: the function itself, called here as the legacy `sign` still calls it.)
            actual.requestSignIn("rq.A_b~c-9");
            expect(posted.mock.calls).toEqual([[{ type: "PSIBASE_SIGN_IN_REQUIRED", enter: "rq.A_b~c-9" }, "*"]]);
        } finally {
            vault.signIn.mockReset();
            if (was) Object.defineProperty(window, "parent", was);
            else delete (window as { parent?: unknown }).parent;
        }
    });

    it("QUEUE: the turns that ask who is signed in, issued while the vault is asked, run only after the submit", async () => {
        const { supervisor, calls } = signingSupervisor("alice");
        const first = deferred<typeof SIGNED>();
        vault.request.mockReturnValueOnce(first.promise).mockResolvedValue(SIGNED);
        const one = supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "a")]));
        await vi.waitFor(() => expect(vault.request).toHaveBeenCalledTimes(1));
        const before = calls.length;
        const turns = [
            supervisor.hostIdentity(ORIGIN),
            supervisor.ownEventsIdentity(ORIGIN).catch(() => undefined),
        ];
        for (const turn of turns) expect(await settled(turn)).toBe(false);
        // None of them has asked a plugin anything.
        expect(calls.length).toBe(before);
        first.resolve(SIGNED);
        await one;
        await Promise.all(turns);
        expect(calls.length).toBeGreaterThan(before);
    });

    it("NOT QUEUED, AND HARMLESS: the chain moving, while the vault is asked, runs no plugin of the page's, leaves the state alone and pushes nothing", async () => {
        const { supervisor, calls, pushed } = signingSupervisor("alice");
        const first = deferred<typeof SIGNED>();
        vault.request.mockReturnValueOnce(first.promise).mockResolvedValue(SIGNED);
        const one = supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "a")]));
        await vi.waitFor(() => expect(vault.request).toHaveBeenCalledTimes(1));
        const before = calls.length;
        const state = () => (supervisor as unknown as { hostTx?: object }).hostTx;
        const held = state();
        // own-events.ts: the chain moved (what queries answered a moment ago is forgotten).
        chainMoved();
        expect(calls.length).toBe(before);
        expect(state()).toBe(held);
        expect(pushed).toEqual([]);
        first.resolve(SIGNED);
        await one;
        expect(pushed).toHaveLength(1);
    });

    it("THE RECEIPT IS THE LAST ROUND'S: what was read of a push's reply is reset where a round begins, so a transaction made again carries no block or floor from the round before", async () => {
        const { supervisor } = signingSupervisor("alice");
        const answer = deferred<typeof SIGNED>();
        vault.request.mockReturnValue(answer.promise);
        const inBlock = (number: number) => ({ level: "block", outcome: "ok", id: "cd".repeat(32), block: { number, id: "cd".repeat(32) } });
        node.reply = inBlock(77);
        const submit = supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        await vi.waitFor(() => expect(vault.request).toHaveBeenCalledTimes(1));
        const state = (supervisor as unknown as { hostTx: { block: number; floor: number; seen: number } }).hostTx;
        // The first round was cut off before any push: nothing was read.
        expect(state).toMatchObject({ block: 0, floor: 0, seen: 0 });
        // As if a round before had left something behind.
        state.block = 99;
        state.floor = 99;
        // And the node now names no block for the push that is made: the receipt must say so, not 99.
        node.headers = [{ key: "psibase-block", value: "81" }];
        node.reply = undefined;
        answer.resolve(SIGNED);
        expect(await submit).toEqual({ block: 0, floor: 0 });
        // With a block named, it is that round's.
        node.reply = inBlock(90);
        vault.request.mockResolvedValue(SIGNED);
        expect(await signingSupervisor("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).toEqual({ block: 90, floor: 90 });
        node.headers = [];
        node.reply = undefined;
    });

    it("ONE PUSH, AND ITS ADDRESS: across rounds exactly one push leaves, in the last round, asking for its block", async () => {
        const { supervisor, pushed } = signingSupervisor("alice");
        vault.request.mockResolvedValue(SIGNED);
        node.sentTo.length = 0;
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        expect(pushed).toHaveLength(1);
        expect(node.sentTo).toHaveLength(1);
        expect(new URL(node.sentTo[0]).searchParams.get("wait_for")).toBe("block");
    });

    it("A SIGNATURE IS FOR ONE DIGEST: a round whose transaction differs asks the vault again, and the first answer is not used", async () => {
        // The first round's transaction lives a second less than the one the rounds after it build.
        const built: Uint8Array[] = [];
        const signatures: string[] = [];
        const made = supervisorWith("alice", -1, (added, _push, carried, { sign, send }) => {
            const packed = transactionFor(added, carried, PUBLIC_KEY, KEY_CHECKER, built.length === 0 ? { expiration: THE_HEAD.headTime + 7n } : {});
            built.push(packed);
            const signature = sign(PUBLIC_KEY, packed);
            signatures.push(hex(signature));
            send(packSignedTransaction(packed, [signature]));
        }, true);
        vault.request
            .mockResolvedValueOnce({ ok: true, value: { signature: new Uint8Array(64).fill(0x11) } })
            .mockResolvedValueOnce({ ok: true, value: { signature: new Uint8Array(64).fill(0x22) } });
        await made.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        expect(vault.request).toHaveBeenCalledTimes(2);
        // (Three rounds: the first is cut off for its own hash, the second for the other, the third pushes what the second built.)
        expect(vault.request.mock.calls.map((c) => hex((c[2] as { digest: Uint8Array }).digest))).toEqual([hex(signsFor(built[0])), hex(signsFor(built[1]))]);
        // The signature that was used is the one made for the transaction that was pushed.
        expect(signatures).toEqual(["22".repeat(64)]);
        expect(made.pushed).toHaveLength(1);
    });
});

// ------------------------------------------------ what a call leaves behind
//
// A submit, and a legacy call, hold the plugins' clock, keep the vault's
// answers and the keys handed in for the transaction, and keep their
// queries' answers for their rounds. However they end, none of it is left
// for the next call.

describe("what is left when a call is over", () => {
    beforeEach(() => {
        vi.clearAllMocks();
        sealed.users = {};
    });
    afterEach(() => vi.restoreAllMocks());

    const left = (supervisor: Supervisor) => {
        const s = supervisor as unknown as { hostTx?: unknown; vaultAnswers: Map<string, unknown>; transientKeys: Map<string, unknown> };
        // (`hostTx` holds what was read of the push's reply too, `block` and `floor`: gone with it.)
        return { clock: heldPluginClock(), hostTx: s.hostTx, answers: s.vaultAnswers.size, transient: s.transientKeys.size, rounds: queryRoundsOpen() };
    };
    const NOTHING = { clock: undefined, hostTx: undefined, answers: 0, transient: 0, rounds: false };
    /** A legacy call made after `began`: the time its plugins are told is that call's own. */
    const nextCallSeesItsOwnTime = async (supervisor: Supervisor, began: number) => {
        vi.spyOn(supervisor as unknown as { replyToParent: () => void }, "replyToParent").mockImplementation(() => undefined);
        let during: number | undefined;
        vi.spyOn(supervisor as unknown as { call: (args: unknown) => unknown }, "call").mockImplementation(() => {
            during = heldPluginClock();
            return null;
        });
        await new Promise((r) => setTimeout(r, 5));
        const now = Date.now();
        await supervisor.entry(ORIGIN, "id-next", { service: "tokens", plugin: "plugin", intf: "queries", method: "issuedTokens", params: [] });
        expect(during).toBeGreaterThanOrEqual(now);
        expect(during).toBeGreaterThan(began);
        expect(left(supervisor)).toEqual(NOTHING);
    };

    it("a submit that succeeds: while the vault is asked the clock is held, the state is set and the answers are kept; afterwards nothing is", async () => {
        const { supervisor } = signingSupervisor("alice");
        const answer = deferred<typeof SIGNED>();
        vault.request.mockReturnValue(answer.promise);
        const began = Date.now();
        const submit = supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        await vi.waitFor(() => expect(vault.request).toHaveBeenCalledTimes(1));
        const during = left(supervisor);
        expect(during.clock).toBeGreaterThanOrEqual(began);
        expect(during.hostTx).toBeDefined();
        expect(during.rounds).toBe(true);
        answer.resolve(SIGNED);
        await submit;
        expect(left(supervisor)).toEqual(NOTHING);
        await nextCallSeesItsOwnTime(supervisor, during.clock!);
    });

    it.each([
        ["locked", { ok: false, code: "locked", detail: { account: "alice" } }, /^needs-user/],
        ["no-key", { ok: false, code: "no-key", detail: { publicKey: "" } }, /alice/],
        ["another failure", { ok: false, code: "failed", message: "the vault could not be reached" }, /^host: the vault could not be reached/],
    ])("a submit the vault refuses (%s)", async (_name, answer, says) => {
        const { supervisor } = signingSupervisor("alice");
        vault.request.mockResolvedValue(answer);
        const began = Date.now();
        await expect(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(says);
        expect(left(supervisor)).toEqual(NOTHING);
        await nextCallSeesItsOwnTime(supervisor, began - 1);
    });

    it("a submit in which a round throws (an action cannot be added), in the first round and in the round after the signature", async () => {
        const first = supervisorWith("alice", 0);
        await expect(first.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(/could not be added/);
        expect(left(first.supervisor)).toEqual(NOTHING);
        // The add of the SECOND round fails: the first was cut off for the signature.
        const signatures: string[] = [];
        const second = supervisorWith("alice", 1, (added, push) => {
            signatures.push(hex(second.supervisor.sign(DIGEST, PUBLIC_KEY)));
            push(added);
        });
        vault.request.mockResolvedValue(SIGNED);
        const began = Date.now();
        await expect(second.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(/could not be added/);
        expect(vault.request).toHaveBeenCalledTimes(1);
        expect(left(second.supervisor)).toEqual(NOTHING);
        await nextCallSeesItsOwnTime(second.supervisor, began - 1);
    });

    it("a submit that needs a question nobody here can ask (needs-user)", async () => {
        const made = supervisorWith("alice", -1, () => made.supervisor.requestPrompt(), true);
        const began = Date.now();
        await expect(made.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).rejects.toThrow(/^needs-user/);
        expect(left(made.supervisor)).toEqual(NOTHING);
        await nextCallSeesItsOwnTime(made.supervisor, began - 1);
    });

    it("NEEDS-USER TEXTS are sentences: none begins `<app> <request>: `, the shape the broker of client plugins keeps for itself", async () => {
        const texts: string[] = [];
        const text = async (run: Promise<unknown>) => {
            const message = await run.then(
                () => "",
                (e: Error) => e.message,
            );
            expect(message).toMatch(/^needs-user: /);
            texts.push(message);
        };
        vault.request.mockResolvedValueOnce({ ok: false, code: "locked", detail: { account: "alice" } });
        await text(signingSupervisor("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])));
        vault.request.mockResolvedValueOnce({ ok: false, code: "no-key", detail: { publicKey: "" } });
        await text(signingSupervisor("alice").supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])));
        const prompting = supervisorWith("alice", -1, () => prompting.supervisor.requestPrompt(), true);
        await text(prompting.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])));
        expect(texts).toHaveLength(3);
        for (const message of texts) expect(message).not.toMatch(/^needs-user: \S+ \S+: /);
    });

    it("a LEGACY call, each way it ends: done, a plugin's error, the vault refusing, a prompt", async () => {
        const run = async (plugin: (supervisor: Supervisor) => unknown, answer?: object) => {
            const { supervisor } = supervisorWith("alice");
            const replies: unknown[] = [];
            vi.spyOn(supervisor as unknown as { replyToParent: (id: string, result: unknown) => void }, "replyToParent").mockImplementation((_id, result) => {
                replies.push(result);
            });
            let during: ReturnType<typeof left> | undefined;
            vi.spyOn(supervisor as unknown as { call: (args: { service: string; plugin: string }) => unknown }, "call").mockImplementation((args) => {
                // The supervisor's own questions (who is signed in, the transaction's start and end) are answered;
                // the page's call is the plugin under test.
                if (args.service === "host" && args.plugin === "accounts") return "alice";
                if (args.service !== "tokens") return null;
                during = left(supervisor);
                return plugin(supervisor);
            });
            if (answer) vault.request.mockResolvedValue(answer);
            const began = Date.now();
            await supervisor.entry(ORIGIN, "id", { service: "tokens", plugin: "plugin", intf: "transfer", method: "send", params: [] });
            expect(during?.clock).toBeGreaterThanOrEqual(began);
            expect(during?.rounds).toBe(true);
            expect(left(supervisor)).toEqual(NOTHING);
            expect(replies).toHaveLength(1);
            await nextCallSeesItsOwnTime(supervisor, began - 1);
            return replies[0];
        };
        // Done, with a signature from the vault on the way.
        expect(await run((s) => hex(s.sign(DIGEST, PUBLIC_KEY)), SIGNED)).toBe("ab".repeat(64));
        expect(vault.request).toHaveBeenCalledTimes(1);
        // A plugin's error.
        await run(() => {
            throw new Error("the plugin failed");
        });
        // The vault refuses: locked, and no key.
        await run((s) => s.sign(DIGEST, PUBLIC_KEY), { ok: false, code: "locked", detail: { account: "alice" } });
        vault.noteMissing.mockClear();
        vault.signIn.mockClear();
        await run((s) => s.sign(DIGEST, PUBLIC_KEY), { ok: false, code: "no-key", detail: { publicKey: "" } });
        // (An app's page that finds no key is sent to sign in, with a note of the account.)
        expect(vault.noteMissing).toHaveBeenCalledWith("alice");
        expect(vault.signIn).toHaveBeenCalled();
        // A prompt.
        await run((s) => s.requestPrompt());
    });
});

// A TRANSACTION SENT IN THE BACKGROUND (host/consent.ts BACKGROUND; ../BACKGROUND-SEND.md), where the key is reached:
// the check is made here once more, and the person's switch is read from THIS origin's own record
// (host/background-store.ts), whatever the host and the frame found. It is signed only for a page of the app that
// the dock carries (the dock is where the person is told of it); and a failure says whether the signed transaction
// had left for the node. (IndexedDB here is host/idb-fake.ts.)
describe("Supervisor.hostSubmit: a transaction no page asked for (sent in the background)", () => {
    const kept = fakeIndexedDb();
    const switches = idbBackground(kept.idb, () => undefined);
    /** The dock's origin: its frame hands on what a page it carries sends (`view`: the app of that page). */
    const HOME = "http://home.psibase.localhost:8080";
    /** As the dock's frame hands it over: tokens' own plugin sent it with `submit_under`, of its own accord, with words, through a page of tokens that the dock carries. */
    const background = () => ({ ...tx([action("tokens", "burn")], { under: "tokens" }), view: "tokens", background: { words: "burn what expired" } });
    /** A plugin's failure as the glue throws it: what the legacy `transact` plugin says when the node refused what it pushed, and what any plugin says that fails. */
    const pluginFailed = (message: string) => Object.assign(new Error("ComponentError"), { payload: { code: 0, message, producer: { service: "transact", plugin: "admin" } } });
    /** What a submit failed with: its text, and whether it says the signed transaction had left for the node. */
    const failedWith = (submit: Promise<unknown>) => submit.then(() => undefined, (e: Error & { sent?: unknown }) => [e.message, e.sent]);
    beforeEach(() => {
        node.status = 200;
        node.headers = [];
        node.reply = undefined;
        node.uri = PUSH;
        node.sentTo = [];
        vi.clearAllMocks();
        vault.request.mockReset();
        vault.request.mockResolvedValue({ ok: true, value: { signature: SIGNATURE } });
        sealed.users = {};
        vi.stubGlobal("indexedDB", kept.idb);
        // (The test's supervisor asks which services each plugin's names map to: answered here, "no map", so that
        // nothing leaves this process.)
        vi.stubGlobal("fetch", async () => new Response(JSON.stringify({ data: { depsFor: null } }), { status: 200, headers: { "Content-Type": "application/json" } }));
    });
    afterEach(() => {
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
    });

    it("is refused while the switch is not on for this account and this app in this origin's record (never asked; off; another account's; another app's; another network's)", async () => {
        const refused = async () => {
            const { supervisor, pushed } = supervisorWith("alice");
            await expect(supervisor.hostSubmit(HOME, "alice", background())).rejects.toThrow('host: "Background transactions" is not switched on for tokens as alice on this device');
            expect(pushed).toEqual([]);
        };
        await refused();
        await switches.set("chain-id", "alice", "tokens", false, "Burn what expired");
        await switches.set("chain-id", "bob", "tokens", true, "Burn what expired");
        await switches.set("chain-id", "alice", "symbol", true, "Burn what expired");
        await switches.set("another-chain", "alice", "tokens", true, "Burn what expired");
        await refused();
    });

    it("is signed once the switch is on there; without the mark the same transaction is refused as it always was", async () => {
        await switches.set("chain-id", "alice", "tokens", true);
        const { supervisor, calls, pushed } = supervisorWith("alice");
        await supervisor.hostSubmit(HOME, "alice", background());
        expect(pushed).toHaveLength(1);
        expect(addsOf(calls).map((a) => [a.service, a.method])).toEqual([["tokens", "burn"]]);
        const plain = supervisorWith("alice");
        await expect(plain.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "burn")], { under: "tokens" }))).rejects.toThrow(/a standing permission is another app's/);
        expect(plain.pushed).toEqual([]);
    });

    it("A VIEW IS TAKEN FROM THE DOCK'S ORIGIN ALONE (the origin's app is the dock's BY NUMBER), and the page's app is an account's name: refused before anything is checked, though the switch is on", async () => {
        await switches.set("chain-id", "alice", "tokens", true);
        /** What the submit failed with, and how many transactions left. */
        const refused = async (origin: string, transaction: Parameters<Supervisor["hostSubmit"]>[2]) => {
            const { supervisor, pushed } = supervisorWith("alice");
            const said = await failedWith(supervisor.hostSubmit(origin, "alice", transaction));
            return [said?.[0], pushed.length];
        };
        // THE FAULT: the view is taken from any origin, and the transaction is signed for the app it names.
        expect(await refused(ORIGIN, background())).toEqual(["host: only the dock speaks for an app it names", 0]);
        // THE FAULT: an origin is the dock's by how its name begins.
        expect(await refused("http://homes.psibase.localhost:8080", background())).toEqual(["host: only the dock speaks for an app it names", 0]);
        // AN ORIGIN WHOSE FIRST LABEL IS NO ACCOUNT'S NAME has no number: it is not the dock's, and it is no app's page.
        // THE FAULT: an origin with no number is turned away before the view is looked at, in the other sentence.
        expect(await refused("http://a_b.psibase.localhost:8080", background())).toEqual(["host: only the dock speaks for an app it names", 0]);
        // THE FAULT: the origin's app is not looked at where no view is named, and what follows reads the name of no app.
        expect(await refused("http://a_b.psibase.localhost:8080", tx([action("tokens", "burn")]))).toEqual(["host: the page that asked is not an app's", 0]);
        // THE DOCK NAMES WHAT IS NO ACCOUNT'S NAME: it has no number either. THE FAULT: the same, where a view is named.
        expect(await refused(HOME, { ...background(), view: "Not An App" })).toEqual(["host: the page that asked is not an app's", 0]);
    });

    it("THE LOG OF WHAT IS SENT is told it is one, with its host's words and the app it is for (`sendingFor`, which the push reads: plugin/plugin-host.ts); a transaction a page asked for is told neither", async () => {
        await switches.set("chain-id", "alice", "tokens", true);
        /** What the signer says at the moment each push passes the door. */
        const saidAtPush = (supervisor: Supervisor) => {
            const said: unknown[] = [];
            const check = supervisor.checkOutgoing.bind(supervisor);
            vi.spyOn(supervisor, "checkOutgoing").mockImplementation((request) => {
                said.push(supervisor.sendingFor());
                return check(request);
            });
            return said;
        };
        const unasked = supervisorWith("alice");
        const said = saidAtPush(unasked.supervisor);
        await unasked.supervisor.hostSubmit(HOME, "alice", background());
        expect(said).toEqual([{ app: "tokens", shell: "home", background: true, words: "burn what expired" }]);
        // (Over: nothing is being signed, and nothing is said.)
        expect(unasked.supervisor.sendingFor()).toBeUndefined();
        const asked = supervisorWith("alice");
        const plain = saidAtPush(asked.supervisor);
        await asked.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "transfer")]));
        expect(plain).toEqual([{ app: "tokens" }]);
    });

    it("is refused from the app's page AT ITS OWN ADDRESS, though the switch is on there: no dock is above that page to tell the person, and nothing is signed", async () => {
        await switches.set("chain-id", "alice", "tokens", true);
        const { supervisor, pushed } = supervisorWith("alice");
        const { view: _carried, ...own } = background();
        await expect(supervisor.hostSubmit(ORIGIN, "alice", own)).rejects.toThrow("host: no page of tokens is open in Home, where the person is told of each transaction sent in the background");
        expect(pushed).toEqual([]);
    });

    it("A FAILURE SAYS WHETHER THE SIGNED TRANSACTION HAD LEFT FOR THE NODE: marked `sent` when a push passed the door before it failed, whatever it failed with; unmarked when nothing left", async () => {
        await switches.set("chain-id", "alice", "tokens", true);
        const submitted = (finish?: Parameters<typeof supervisorWith>[2]) => {
            const made = supervisorWith("alice", -1, finish);
            return { ...made, failed: failedWith(made.supervisor.hostSubmit(HOME, "alice", background())) };
        };
        // The node refused what was pushed: the legacy plugin says so, and it reaches the host as the network's word.
        const refused = submitted((added, push) => {
            push(added);
            throw pluginFailed("the order is gone");
        });
        expect(await refused.failed).toEqual(["chain: the order is gone", true]);
        expect(refused.pushed).toHaveLength(1);
        // It left, and what came back is no plugin's word (the answer could not be read).
        const lost = submitted((added, push) => {
            push(added);
            throw new Error("the node's answer could not be read");
        });
        expect(await lost.failed).toEqual(["the node's answer could not be read", true]);
        // It left, and then something asked for a question nobody can be asked here.
        const asking: { supervisor?: Supervisor } = {};
        const prompted = submitted((added, push) => {
            push(added);
            asking.supervisor!.requestPrompt();
        });
        asking.supervisor = prompted.supervisor;
        expect(await prompted.failed).toEqual(["needs-user: this needs a question the supervisor cannot ask from here", true]);
        // NOTHING LEFT: a plugin failed while the transaction was made (the same word of the network, and no mark).
        const unmade = submitted(() => {
            throw pluginFailed("the action could not be added");
        });
        expect(await unmade.failed).toEqual(["chain: the action could not be added", undefined]);
        expect(unmade.pushed).toEqual([]);
        // NOTHING LEFT: the check refused it (the switch, turned off in this origin's record).
        await switches.set("chain-id", "alice", "tokens", false);
        const off = submitted();
        expect(await off.failed).toEqual(['host: "Background transactions" is not switched on for tokens as alice on this device', undefined]);
        expect(off.pushed).toEqual([]);
    });
});

// ---------------------------------------- the head a transaction is signed for
//
// doc/consensus/claims.md, section 8, the order a signer keeps: the person's yes; then the chain's head, read ONCE
// for one signing and never out of what was remembered; the transaction built for that head; the key store asked
// to sign the hash for that head's block; the push. After a refusal that names a block nothing signs again by
// itself. The head is the vector file's (`PACKED_HEAD`, above). The node is stood in for by the function this frame
// reads the head through (`Supervisor.readHead`), and the clock by the one it counts a transaction's life on
// (`signingClock`). NO NODE SERVES THIS HEAD YET: nothing here is a walk.

/** What a signer does otherwise than it should (nothing given: as it should). */
type How = {
    /** The header's index, where it is not the head's. */
    index?: number;
    budget?: number;
    flags?: number;
    expiration?: bigint;
    /** What the key store is asked to sign, where it is not the hash for the head's block and the transaction's id. */
    digest?: (id: Uint8Array, head: SigningHead) => Uint8Array;
    /** The actions the transaction is built of, where they are not the ones that were added. */
    actions?: <T>(added: T[]) => T[];
    /** The key the transaction's claim names, where it is not the one the key store is asked to sign with. */
    claim?: Uint8Array;
    /** What `finish-tx` does once its push was answered (a refusal it throws). */
    then?: () => void;
};
/** A plugin's failure as the glue throws it: what the legacy `transact` plugin says when the node refused what it pushed. */
const refusedBy = (message: string) => Object.assign(new Error("ComponentError"), { payload: { code: 0, message, producer: { service: "transact", plugin: "admin" } } });
/**
 * A supervisor whose `finish-tx` signs as a signer does: it asks the host for the signing's head (as the plugin's
 * GET of /common/tapos/head does: plugin/plugin-host.ts), builds the transaction for the head IT WAS HANDED, has the
 * key store sign the hash for that head's block, and pushes. `events`: the check answering, the node asked for its
 * head, the key store asked, the push, in the order they happened. `nodeSays`: what the node answers for its head.
 */
const headSigner = (how: How = {}, nodeSays: () => { status: number; body?: Uint8Array } = () => ({ status: 200, body: PACKED_HEAD })) => {
    const events: string[] = [];
    const made = supervisorWith(
        "alice",
        -1,
        (added, _push, _carried, { send }) => {
            const head = readSigningHead(made.supervisor.headForSigning()!.body!.val as Uint8Array);
            const packed = packTransaction(
                named(how.actions ? how.actions(added) : added),
                {
                    expiration: how.expiration ?? head.headTime + 8n,
                    flags: how.flags ?? 0,
                    refBlockIndex: how.index ?? head.refBlockIndex,
                    claimBudget: how.budget ?? transactionBytes.signatureBudget(head.claimGasLimit, head.claimGasSetup, 1)!,
                },
                [{ verifier: KEY_CHECKER, data: how.claim ?? KEY }],
            );
            const id = sha256(packed);
            const signature = made.supervisor.sign(how.digest ? how.digest(id, head) : sha256(transactionBytes.signedPreimage(head.refBlockId, id)), KEY);
            send(packSignedTransaction(packed, [signature]));
            events.push("push");
            how.then?.();
        },
        true,
    );
    const state = { reads: 0, now: 1_000_000 };
    made.supervisor.readHead = () => {
        state.reads++;
        events.push("head");
        return nodeSays();
    };
    made.supervisor.signingClock = () => state.now;
    const s = made.supervisor as unknown as { checkHostSubmit: (...a: unknown[]) => Promise<unknown> };
    const check = s.checkHostSubmit.bind(made.supervisor);
    vi.spyOn(s, "checkHostSubmit").mockImplementation(async (...a) => {
        const answer = await check(...a);
        events.push("checked");
        return answer;
    });
    vault.request.mockClear();
    vault.request.mockImplementation(async () => {
        events.push("vault");
        return SIGNED;
    });
    return { ...made, events, state };
};
/** How a submit ended, in one: its words ("done", or the failure's), how many transactions left, how often the key store was asked, and the node for its head. */
const ended = async (made: ReturnType<typeof headSigner>) => [
    await made.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])).then(
        () => "done",
        (e: Error) => e.message,
    ),
    made.pushed.length,
    vault.request.mock.calls.length,
    made.state.reads,
];

describe("Supervisor.hostSubmit: the head a transaction is signed for", () => {
    beforeEach(() => {
        node.status = 200;
        node.headers = [];
        node.reply = undefined;
        node.uri = PUSH;
        node.sentTo = [];
        vi.clearAllMocks();
        vault.request.mockReset();
        sealed.users = {};
        // (The test's supervisor asks which services each plugin's names map to: answered here, "no map", so that
        // nothing leaves this process. The group before this one takes every stand-in of a global away when it ends.)
        vi.stubGlobal("fetch", async () => new Response(JSON.stringify({ data: { depsFor: null } }), { status: 200, headers: { "Content-Type": "application/json" } }));
    });
    afterEach(() => {
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
    });

    it("THE ORDER: the check answers; then the head is read, once; the transaction is made again for the same head; the key store is asked once; one push", async () => {
        const made = headSigner();
        await made.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        // (So it is in the real flow: in every round the check comes first and `finish-tx`, where the head is read, last.)
        expect(made.events).toEqual(["checked", "head", "vault", "checked", "push"]);
    });

    it("A TRANSACTION WHOSE SIGNER NEVER ASKED FOR THE HEAD DOES NOT LEAVE, though it is the checked one and built and signed as for the block the chain is at: this signing read no head to hold it to", async () => {
        signer.readsHead = false;
        const made = supervisorWith("alice");
        let reads = 0;
        made.supervisor.readHead = () => (reads++, { status: 200, body: PACKED_HEAD });
        vault.request.mockResolvedValue(SIGNED);
        const said = await made.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])).then(
            () => "done",
            (e: Error) => e.message,
        );
        expect([said, made.pushed.length, reads]).toEqual(["host: the transaction about to be sent is signed for no head: its signing read none", 0, 0]);
    });

    it("THE HEAD IS ASKED OF THIS ORIGIN'S OWN NODE, at the address every node answers it, where nobody gave the frame another reader", () => {
        const opened: unknown[] = [];
        vi.stubGlobal(
            "XMLHttpRequest",
            class {
                status = 0;
                responseText = "";
                open(...args: unknown[]) {
                    opened.push(args);
                }
                // (What the request says of the browser's cache is host/signing-head.test.ts's.)
                setRequestHeader() {}
                overrideMimeType() {}
                send() {
                    this.status = 404;
                }
            },
        );
        expect([new Supervisor().readHead(), opened]).toEqual([{ status: 404, body: new Uint8Array(0) }, [["GET", "/common/tapos/head", false]]]);
    });

    it("OUTSIDE `finish-tx` NO SIGNING IS IN HAND: asked while an action is added, in the first round and in the round made again, the host says so and the node is not asked", async () => {
        const made = headSigner();
        const outside: unknown[] = [];
        const call = made.supervisor.call.bind(made.supervisor);
        vi.spyOn(made.supervisor, "call").mockImplementation((args) => {
            if (args.method === ADD) outside.push([made.supervisor.headForSigning(), made.state.reads]);
            return call(args);
        });
        await made.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        // Round one: before the head was read at all. Round two: after `finish-tx` was cut off for the signature.
        expect(outside).toEqual([
            [undefined, 0],
            [undefined, 1],
        ]);
    });

    it("WHAT THE KEY STORE IS ASKED TO SIGN is the hash for the head's block and the pushed transaction's id, handed to it as it is", async () => {
        const made = headSigner();
        await made.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        const signs = sha256(transactionBytes.signedPreimage(THE_HEAD.refBlockId, sha256(transactionOfSigned(made.pushed[0]))));
        // (Its 32 bytes, as bytes: the hex of them in their place is not what the vault's frame reads.)
        expect(vault.request.mock.calls.map((c) => (c[2] as { digest: Uint8Array }).digest)).toEqual([signs]);
    });

    it("WHAT IS NOT SIGNED FOR THE HEAD DOES NOT LEAVE: a signature over the bare id (as the form that left was signed); a header that names another block; claims with a budget of 0", async () => {
        const NOT = "host: the transaction about to be sent is not signed for the head that was read: ";
        const rows: [string, How, string][] = [
            ["the bare id", { digest: (id) => id }, `${NOT}what the key store signed is not this transaction for the block its header names`],
            ["a header that names another block", { index: 4 }, `${NOT}the transaction's header does not name the block it would be signed for`],
            ["claims with a budget of 0", { budget: 0 }, `${NOT}it carries claims and states no budget for their proofs`],
        ];
        for (const [what, how, says] of rows) expect(await ended(headSigner(how)), what).toEqual([says, 0, 1, 1]);
    });

    it.each<[string, How, string]>([
        ["an action the check did not see", { actions: (added) => [...added, added[0]] }, "its actions are not the checked actions"],
        ["a claim of another key than the key store signed with", { claim: Uint8Array.from(KEY, (b, i) => (i === KEY.length - 1 ? b ^ 1 : b)) }, "its key claim is not the key the key store signed with"],
    ])("SIGNED FOR THE HEAD, IT IS STILL HELD TO WHAT WAS CHECKED (%s): it does not leave", async (_name, how, why) => {
        expect(await ended(headSigner(how))).toEqual([`host: the transaction about to be sent is not the one that was checked: ${why}`, 0, 1, 1]);
    });

    it.each([
        ["the chain has no head yet (404)", { status: 404 }, "host: the chain has no head block yet: nothing was signed"],
        ["the request failed", { status: 503 }, "host: the chain's head could not be read (the node answered 503): nothing was signed"],
        ["the answer does not hold together", { status: 200, body: PACKED_HEAD.subarray(0, 66) }, "host: the node's answer for the chain's head does not hold together (not a packed signing head): nothing was signed"],
    ])("NO HEAD, NO SIGNATURE (%s): the key store is not asked, nothing is pushed, and the node is not asked again", async (_name, answer, says) => {
        expect(await ended(headSigner({}, () => answer))).toEqual([says, 0, 0, 1]);
    });

    it("AFTER THE REFUSAL THAT NAMES A BLOCK NOTHING SIGNS AGAIN BY ITSELF: one head, one question to the key store, one push, and the person reads the refusal", async () => {
        const made = headSigner({
            then: () => {
                throw refusedBy("the transaction names a block this chain does not hold");
            },
        });
        expect(await ended(made)).toEqual(["chain: the transaction names a block this chain does not hold", 1, 1, 1]);
    });

    it("SIGNED ELSEWHERE IS A NEW SIGNING: after its own check the head is read once more for it", async () => {
        let finishes = 0;
        const made = headSigner({
            then: () => {
                if (finishes++ === 0) throw refusedBy("Another transaction of alice was signed elsewhere a moment ago: try again.");
            },
        });
        await made.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        expect(made.events).toEqual(["checked", "head", "vault", "checked", "push", "checked", "head", "vault", "checked", "push"]);
    });

    it("TOO LATE: a hash-mode transaction whose signature comes when its life is over is not pushed, is not signed a second time, and ends in one plain sentence", async () => {
        const made = headSigner();
        // The transaction lives 8 seconds from its head's time, and the key store takes 8 seconds of the host's clock to answer.
        vault.request.mockImplementation(async () => {
            made.state.now += 8_000;
            return SIGNED;
        });
        expect(await ended(made)).toEqual(["host: the signature came later than this transaction can live; nothing was sent. Try again.", 0, 1, 1]);
    });

    it("a millisecond sooner it leaves; and a SEQUENCED transaction, whose header holds no time, leaves however late", async () => {
        const made = headSigner();
        vault.request.mockImplementation(async () => {
            made.state.now += 7_999;
            return SIGNED;
        });
        expect(await ended(made)).toEqual(["done", 1, 1, 1]);
        const sequenced = headSigner({ flags: 2, expiration: 41n });
        vault.request.mockImplementation(async () => {
            sequenced.state.now += 1_000_000_000;
            return SIGNED;
        });
        expect(await ended(sequenced)).toEqual(["done", 1, 1, 1]);
    });

    it.each([
        ["locked", { ok: false, code: "locked", detail: { account: "alice" } }, "needs-user: alice's vault is locked. Use your passkey to unlock it, then try again."],
        ["no key", { ok: false, code: "no-key", detail: { publicKey: "" } }, "needs-user: no key for alice is kept in this browser. Use your passkey to sign in to alice again, then try again."],
    ])("THE KEY STORE DOES NOT SIGN (%s): the head was read once, nothing is pushed, and the signing ends there", async (_name, answer, says) => {
        const made = headSigner();
        vault.request.mockImplementation(async () => answer);
        expect(await ended(made)).toEqual([says, 0, 1, 1]);
    });

    /** A push of a transaction built for that head: with a signing still in hand, long after, it would be found too late. */
    const pushLater = (supervisor: Supervisor) =>
        supervisor.checkOutgoing({
            uri: PUSH,
            method: "POST",
            headers: [],
            body: { tag: "bytes", val: packSignedTransaction(packTransaction(named([{ sender: "alice", ...action("tokens") }]), { expiration: THE_HEAD.headTime + 8n, flags: 0, refBlockIndex: THE_HEAD.refBlockIndex, claimBudget: 0 }), []) },
        });

    it.each<[string, () => ReturnType<typeof headSigner>]>([
        ["done", () => headSigner()],
        [
            "the key store refused",
            () => {
                const made = headSigner();
                vault.request.mockImplementation(async () => ({ ok: false, code: "locked", detail: { account: "alice" } }));
                return made;
            },
        ],
        [
            "refused by the node",
            () =>
                headSigner({
                    then: () => {
                        throw refusedBy("the transaction names a block this chain does not hold");
                    },
                }),
        ],
    ])("NOTHING OF A SIGNING IS LEFT when the submit is over, however it ended (%s): a push made afterwards is not held to that head's time", async (_name, make) => {
        const made = make();
        await ended(made);
        made.state.now += 1_000_000;
        expect(() => pushLater(made.supervisor)).not.toThrow();
    });

    /**
     * A legacy page's call (`entry`) whose `finish-tx` signs as a signer does, for the head; the key store answers
     * after `late` ms of the host's clock. Answers what the page was answered, how many transactions left, how often
     * the node was asked for its head, and what the page's own plugin was told when it asked for the signing's head.
     * `later`: a push made long after the call is over (it throws what the door refuses it with).
     */
    const pageCall = async (late = 0, later?: (push: () => void) => void) => {
        const { supervisor } = supervisorWith("alice");
        const replies: unknown[] = [];
        vi.spyOn(supervisor as unknown as { replyToParent: (id: string, result: unknown) => void }, "replyToParent").mockImplementation((_id, result) => void replies.push(result));
        const state = { reads: 0, now: 5_000, pushed: 0, outside: [] as unknown[] };
        supervisor.readHead = () => (state.reads++, { status: 200, body: PACKED_HEAD });
        supervisor.signingClock = () => state.now;
        vi.spyOn(supervisor as unknown as { call: (args: { service: string; plugin: string; method: string }) => unknown }, "call").mockImplementation((args) => {
            if (args.service === "host" && args.plugin === "accounts") return "alice";
            if (args.service === "tokens") {
                state.outside.push(supervisor.headForSigning());
                return "the call's answer";
            }
            if (args.service !== "transact" || args.method !== "finish-tx") return null;
            const head = readSigningHead(supervisor.headForSigning()!.body!.val as Uint8Array);
            const packed = packTransaction(
                named([{ sender: "alice", ...action("tokens") }]),
                { expiration: head.headTime + 8n, flags: 0, refBlockIndex: head.refBlockIndex, claimBudget: transactionBytes.signatureBudget(head.claimGasLimit, head.claimGasSetup, 1)! },
                [{ verifier: KEY_CHECKER, data: KEY }],
            );
            const signature = supervisor.sign(sha256(transactionBytes.signedPreimage(head.refBlockId, sha256(packed))), KEY);
            supervisor.checkOutgoing({ uri: PUSH, method: "POST", headers: [], body: { tag: "bytes", val: packSignedTransaction(packed, [signature]) } });
            state.pushed++;
            return null;
        });
        vault.request.mockClear();
        vault.request.mockImplementation(async () => {
            state.now += late;
            return SIGNED;
        });
        await supervisor.entry(ORIGIN, "id", { service: "tokens", plugin: "plugin", intf: "transfer", method: "send", params: [] });
        state.now += 1_000_000;
        later?.(() => pushLater(supervisor));
        return [replies[0] instanceof Error ? replies[0].message : replies[0], state.pushed, state.reads, state.outside];
    };

    it("A PAGE'S CALL: the head is read once for its signing though its transaction is made twice, and only inside `finish-tx` is a signing in hand", async () => {
        expect(await pageCall()).toEqual(["the call's answer", 1, 1, [undefined, undefined]]);
    });

    it("A PAGE'S CALL, TOO LATE: its transaction is not pushed, and the page is answered the plain sentence; a millisecond sooner it leaves", async () => {
        expect(await pageCall(8_000)).toEqual(["The signature came later than this transaction can live; nothing was sent. Try again.", 0, 1, [undefined, undefined]]);
        expect(await pageCall(7_999)).toEqual(["the call's answer", 1, 1, [undefined, undefined]]);
    });

    it("NOTHING OF A PAGE'S SIGNING IS LEFT when its call is over: a push made afterwards is not held to that head's time", async () => {
        let push: (() => void) | undefined;
        await pageCall(0, (later) => (push = later));
        expect(push).not.toThrow();
    });
});
