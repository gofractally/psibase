// Supervisor.hostSubmit FOR AN ACCOUNT THE HOST MAKES THE TRANSACTION FOR ITSELF (one key its record holds, or
// none): the host packs the list it checked, with the real `transaction-maker.wasm` built from this tree, has the
// vault sign the 32 bytes that stand for it, and pushes. No function of the legacy `transact` plugin is called.
// (An account that signs another way keeps the legacy path: host-submit.test.ts, every case of it.)
// (The last group holds the making itself, host/host-makes.ts `hostMakes`, for every send of the broker's file.)
import { Plugins } from "@/plugin/plugins";
import { Supervisor } from "@/supervisor";
import { TestPlugin } from "@/test/test-plugin";
import { sha256 } from "@noble/hashes/sha256";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { runInNewContext } from "node:vm";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";

import { transactionBytes } from "@psibase/common-lib";
import { readSigningHead } from "@psibase/common-lib/tapos";

import type { Checked, Evidence } from "./host/consent";
import { keyNeededOf } from "./host/failure";
import { hostMakes } from "./host/host-makes";
import type { HowSigned } from "./host/how-signed";
import { type Made, Maker } from "./host/maker";
import { keptSequence } from "./host/sequence-kept";
import { accountNumber, actionsOf, claimsOf, methodNumber, packSignedTransaction, packTransaction, signedOf, taposOf } from "./host/transaction";
import { hashText } from "./stored-checker";
import { makerBuilt, realMaker } from "./test/maker-wasm";
import { byNumber, named } from "./test/named";

vi.mock("./plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins() {}
        async processPlugins() {}
        async awaitReady() {}
    },
}));

const ORIGIN = "http://tokens.psibase.localhost:8080";

const vault = vi.hoisted(() => ({ request: vi.fn(), noteLocked: vi.fn(), noteMissing: vi.fn(), signIn: vi.fn() }));
vi.mock("./vault-client", () => ({
    vaultRequest: vault.request,
    vaultPage: (account: string) => `https://vault.psibase.localhost/#${account}`,
}));
vi.mock("./vault-locked", () => ({ noteVaultLocked: vault.noteLocked, noteKeyMissing: vault.noteMissing }));
vi.mock("./guest-session", async (original) => ({
    ...(await original<typeof import("./guest-session")>()),
    requestSignIn: vault.signIn,
}));
vi.mock("./host/session-reader", () => ({
    readSession: async () => ({ ok: true, session: { user: null, accounts: [] }, names: undefined }),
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

const hexBytes = (digits: string) => Uint8Array.from(digits.match(/../g) ?? [], (b) => parseInt(b, 16));
const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const KEY = hexBytes("3036301006072a8648ce3d020106052b8104000a0322000279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798");
// (A signature is 64 bytes, and the vault's frame answers it as bytes: the host takes no other.)
const SIGNATURE = new Uint8Array(64).fill(7);
/** The hash the account's record holds beside its key, which the check's reading of the key hashes has too. */
const KEY_CHECKER = new Uint8Array(32).fill(0x5a);

// THE HEAD: the vector file's first (doc/consensus/vectors/signed-transaction.json; read, not copied), as the node
// answers it.
const PACKED_HEAD = hexBytes(
    (JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as { signingHead: { packed: string }[] }).signingHead[0].packed,
);
const THE_HEAD = readSigningHead(PACKED_HEAD);
const HEAD_SECONDS = Number(THE_HEAD.headTime);
const TRX = "bc6b9b6d77bdbcf9d27da8549f9a9a417d6c1a751554537fa81e5a3ad678bde8";
const APPLIED = { level: "block", outcome: "ok", id: TRX, block: { number: 61, id: TRX } };

type Named = { service: string; method: string; data: Uint8Array };
const action = (service: string, method = "transfer"): Named => ({ service, method, data: new Uint8Array([1, 2, 3]) });
/** The transaction as the host is handed it: each action written by name here, and by its two numbers there. */
const tx = (actions: Named[], words: { confirm?: boolean; evidence?: Evidence[] } = {}) => ({
    actions: actions.map(byNumber),
    confirm: words.confirm ?? false,
    under: undefined,
    opener: "tokens",
    ...(words.evidence ? { evidence: words.evidence } : {}),
});

/**
 * THE TRANSACTION A SIGNER BUILDS of these actions for the head, as the TypeScript packers pack it (the bytes the
 * legacy path's signer makes for the same head, actions, key and sequence): sequenced, the head's block, a budget
 * for the proofs of its claims; the account's key claim, then the evidence's.
 */
const expected = (user: string, actions: Named[], sequence: number, claims: { verifier: Uint8Array; data: Uint8Array }[]) =>
    packTransaction(
        named(actions.map((a) => ({ sender: user, ...a }))),
        {
            expiration: BigInt(sequence),
            flags: transactionBytes.SEQUENCED_FLAG,
            refBlockIndex: THE_HEAD.refBlockIndex,
            claimBudget: claims.length ? transactionBytes.signatureBudget(THE_HEAD.claimGasLimit, THE_HEAD.claimGasSetup, claims.length)! : 0,
        },
        claims,
    );
/** A transaction's id: the hash of its packed bytes. */
const idOf = (packed: Uint8Array) => sha256(packed);
const signsFor = (packed: Uint8Array) => sha256(transactionBytes.signedPreimage(THE_HEAD.refBlockId, idOf(packed)));
/** The id of a transaction that was pushed, from the signed record as it left. */
const idOfPushed = (signed: Uint8Array) => idOf(signedOf(signed).transaction);
const OWN_CLAIM = { verifier: KEY_CHECKER, data: KEY };

type Call = { plugin: string; method: string };
/** What the node answers a push: its status and its body. A case gives one for each push, in order; the last stands for the rest. */
type Answer = { status: number; body: unknown };

const made = (user: string | null, how: HowSigned = { is: "key", key: KEY, verifier: KEY_CHECKER }, answers: Answer[] = [{ status: 200, body: APPLIED }]) => {
    const calls: Call[] = [];
    const events: string[] = [];
    const pushed: Uint8Array[] = [];
    const state = { user, token: "a-token" as string | null, wrap: (maker: Maker): Maker => maker, makers: 0 };
    const supervisor = new Supervisor();
    supervisor.readHead = () => (events.push("head"), { status: 200, body: PACKED_HEAD });
    supervisor.readKeyHashes = async () => (events.push("check"), [hashText(KEY_CHECKER)]);
    supervisor.readSigner = async () => (events.push("signer"), how);
    supervisor.maker = async () => (++state.makers, state.wrap(await realMaker()));
    const realPush = supervisor.pushSigned;
    supervisor.pushSigned = async (signed) => {
        events.push("push");
        pushed.push(signed);
        const answer = answers[Math.min(pushed.length, answers.length) - 1];
        return { status: answer.status, body: typeof answer.body === "string" ? answer.body : JSON.stringify(answer.body) };
    };
    const plugin = (service: string, name: string, answer: () => unknown) => {
        const one = new TestPlugin({ service, plugin: name }, { call: () => undefined });
        one.call = (_intf, method) => {
            calls.push({ plugin: `${service}:${name}`, method });
            return answer();
        };
        return one;
    };
    const all = [plugin("host", "accounts", () => state.user), plugin("host", "auth", () => state.token), plugin("transact", "admin", () => null), plugin("transact", "plugin", () => null)];
    vi.spyOn(supervisor as unknown as { doPreload: () => Promise<void> }, "doPreload").mockImplementation(async function (this: Supervisor) {
        const plugins = (this as unknown as { plugins: Plugins }).plugins as unknown as { getServiceContext: (service: string) => { plugins: TestPlugin[] } };
        for (const p of all) {
            const ctx = plugins.getServiceContext(p.id.service);
            if (!ctx.plugins.some((e) => e.id.plugin === p.id.plugin)) ctx.plugins.push(p);
        }
    });
    return { supervisor, calls, events, pushed, state, realPush, transact: () => calls.filter((c) => c.plugin.startsWith("transact")).map((c) => c.method) };
};
/** A maker that is the real one but for `toSign`, which a case changes: a fault planted between the check and the vault. */
const faulty = (toSign: (real: Maker, ...args: Parameters<Maker["toSign"]>) => Made) => (real: Maker) =>
    ({ toSign: (...args: Parameters<Maker["toSign"]>) => toSign(real, ...args), signed: real.signed.bind(real), answered: real.answered.bind(real) }) as unknown as Maker;
const failure = async (sent: Promise<unknown>): Promise<Error & { sent?: boolean; refusal?: unknown }> => sent.then(() => { throw new Error("it was sent"); }, (e: Error) => e);

const NO_MAP = JSON.stringify({ data: { depsFor: null } });

describe.skipIf(!makerBuilt)("Supervisor.hostSubmit: the host makes the transaction itself", () => {
    beforeEach(() => {
        vi.clearAllMocks();
        localStorage.clear();
        vault.request.mockReset();
        vault.request.mockImplementation(async () => (events.push("vault"), { ok: true, value: { signature: SIGNATURE } }));
        // (The supervisor asks which services a plugin's names map to: answered here, "no map", so that nothing
        // leaves this process.)
        vi.stubGlobal("fetch", async () => new Response(NO_MAP, { status: 200, headers: { "Content-Type": "application/json" } }));
    });
    afterEach(() => {
        vi.restoreAllMocks();
        vi.unstubAllGlobals();
    });
    /** The order of what a case did, where it looks: filled by the supervisor of the case (`made`), and by the vault. */
    let events: string[] = [];
    const supervisorOf = (...args: Parameters<typeof made>) => {
        const one = made(...args);
        events = one.events;
        return one;
    };

    it("THE SAME BYTES: what is pushed is, byte for byte, the transaction a signer builds of the checked actions for the head (the TypeScript packers'), with the account's key claim and the vault's signature; the vault is asked once, for the hash for the head's block and that transaction's id, with that key; and no function of the `transact` plugin is called. THE ID THE SUBMIT ANSWERS is that transaction's own (the hash of its bytes), whatever id the node's reply names", async () => {
        const { supervisor, pushed, transact } = supervisorOf("alice");
        const actions = [action("tokens", "transfer"), action("tokens", "burn")];
        const packed = expected("alice", actions, HEAD_SECONDS, [OWN_CLAIM]);
        // (The node's reply here names another id, `TRX`: nothing is read out of it for the transaction's.)
        expect(await supervisor.hostSubmit(ORIGIN, "alice", tx(actions))).toEqual({ block: 61, floor: 61, answers: undefined, id: idOf(packed) });
        expect(pushed).toEqual([packSignedTransaction(packed, [SIGNATURE])]);
        // (THE DIGEST AND THE KEY ARE HANDED TO THE VAULT'S FRAME AS BYTES: their hex in their place is another request.)
        expect(vault.request.mock.calls).toEqual([["host", "host", { op: "ks/sign", digest: signsFor(packed), publicKey: KEY }]]);
        expect(transact()).toEqual([]);
    });

    it("THE VAULT'S SIGNATURE IS EXACTLY 64 BYTES, READ BY WHAT IT IS: its hex as text, a byte short, a byte more, a list of numbers and an ArrayBuffer are not understood, in one sentence, and nothing is pushed; 64 bytes cut out of a larger buffer, and 64 bytes of another window, are pushed as they are", async () => {
        for (const signature of [hex(SIGNATURE), SIGNATURE.subarray(1), Uint8Array.of(...SIGNATURE, 7), Array.from(SIGNATURE), SIGNATURE.buffer]) {
            const { supervisor, pushed } = supervisorOf("alice");
            vault.request.mockImplementation(async () => ({ ok: true, value: { signature } }));
            // THE FAULTS: a reader that makes bytes of the text; one that holds the bytes to no size.
            expect((await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])))).message, Object.prototype.toString.call(signature)).toMatch(/^host: the vault's answer was not understood \(the signature is [^)]+\): nothing was sent\. Load the page again\.$/);
            expect(pushed).toEqual([]);
        }
        // (An array made in another realm, as an answer is that the page above this frame heard: `instanceof` says no of it.)
        const elsewhere = runInNewContext("new Uint8Array(64).fill(7)") as Uint8Array;
        expect(elsewhere instanceof Uint8Array).toBe(false);
        for (const signature of [Uint8Array.of(9, ...SIGNATURE, 9).subarray(1, 65), elsewhere]) {
            const { supervisor, pushed } = supervisorOf("alice");
            vault.request.mockImplementation(async () => ({ ok: true, value: { signature } }));
            await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
            // THE FAULT: a reader that asks `instanceof`.
            expect(pushed.map((signed) => signedOf(signed).proofs.map(hex))).toEqual([[hex(SIGNATURE)]]);
        }
    });

    it("THE ORDER: how the account signs is read; the check answers; then the head is read, once; then the vault is asked, once; then the one push", async () => {
        const { supervisor } = supervisorOf("alice");
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        expect(events).toEqual(["signer", "check", "head", "vault", "push"]);
    });

    it("THE SEQUENCE is the account's next after the last this browser signed by this road: the head's time, then one more; kept for the account in this origin's storage, and another account's is its own", async () => {
        const { supervisor, pushed } = supervisorOf("alice");
        const sequences = () => pushed.map((signed) => Number(taposOf(signedOf(signed).transaction).expiration));
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        expect(keptSequence("alice")).toBe(HEAD_SECONDS);
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        expect(sequences()).toEqual([HEAD_SECONDS, HEAD_SECONDS + 1]);
        expect([keptSequence("alice"), keptSequence("bob")]).toEqual([HEAD_SECONDS + 1, null]);
        // (One the chain could not hold is not believed: the maker's rule. What was signed replaces it, so the
        // next is one more again.)
        localStorage.setItem("host:tx-sequence:alice", String(HEAD_SECONDS + 3601));
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        expect([sequences()[2], keptSequence("alice")]).toEqual([HEAD_SECONDS, HEAD_SECONDS]);
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        expect(sequences()[3]).toBe(HEAD_SECONDS + 1);
    });

    it("WHAT THE FRAME'S CONSOLE IS TOLD: of each transaction the host makes, the line the legacy plugin wrote of one it made (the sequence, the account, the actions by name, the count of claims), and that the host made it; a reader of the legacy line reads it", async () => {
        const said = vi.spyOn(console, "log");
        const { supervisor } = supervisorOf("alice");
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "transfer"), action("tokens", "burn")]));
        const lines = said.mock.calls.map((call) => String(call[0])).filter((line) => line.startsWith("Publishing transaction"));
        expect(lines).toEqual([
            `Publishing transaction (sequence ${HEAD_SECONDS} of alice), made by the host: \n` +
                JSON.stringify({ actions: [{ sender: "alice", service: "tokens", method: "transfer" }, { sender: "alice", service: "tokens", method: "burn" }], claims: 1 }, null, 2),
        ]);
        // (As the walks read the legacy plugin's line: packages/user/Supervisor/ui/e2e/replay-modes.mjs, packages/user/Home/ui/e2e/roles.mjs.)
        expect(/Publishing transaction \(sequence (\d+) of ([a-z0-9-]+)\)/.exec(lines[0])?.slice(1)).toEqual([String(HEAD_SECONDS), "alice"]);
        expect([...lines[0].matchAll(/"service": "([^"]+)",?\s*(?:\[console\.log\])?\s*"method": "([^"]+)"/g)].map((x) => `${x[1]}::${x[2]}`)).toEqual(["tokens::transfer", "tokens::burn"]);
    });

    it("THE CHECK is made before anything is read or asked: another service's action, a mixed list, an empty list and what needs a confirmation are refused with no head read, the vault not asked and nothing pushed", async () => {
        for (const [refused, words] of [
            [tx([action("symbol")]), /^host: an action of another service is not signed for a page of tokens unasked$/],
            [tx([action("tokens"), action("symbol")]), /^host: an action of another service is not signed for a page of tokens unasked$/],
            [tx([]), /^host: a transaction with no action$/],
            [tx([action("tokens")], { confirm: true }), /^declined: /],
        ] as const) {
            const { supervisor, pushed } = supervisorOf("alice");
            expect((await failure(supervisor.hostSubmit(ORIGIN, "alice", refused))).message).toMatch(words);
            expect([events.includes("head"), vault.request.mock.calls.length, pushed.length]).toEqual([false, 0, 0]);
        }
    });

    it("THE HOST SIGNS ONLY THE HASH OF THE LIST IT CHECKED (a fault planted in the making): a transaction with an action added, one missing, one changed, or another account's, is handed to no key: the vault is not asked and nothing is pushed", async () => {
        const other = { sender: accountNumber("alice")!, service: accountNumber("tokens")!, method: methodNumber("burn"), data: Uint8Array.of(9) };
        const faults: ((actions: Parameters<Maker["toSign"]>[1]) => Parameters<Maker["toSign"]>[1])[] = [
            (actions) => [...actions, other],
            (actions) => actions.slice(1),
            (actions) => [{ ...actions[0], data: Uint8Array.of(1, 2, 4) }, ...actions.slice(1)],
            (actions) => [{ ...actions[0], sender: accountNumber("mallory")! }, ...actions.slice(1)],
            (actions) => [...actions].reverse(),
        ];
        for (const fault of faults) {
            const { supervisor, pushed, state } = supervisorOf("alice");
            state.wrap = faulty((real, head, actions, claims, sequenced) => real.toSign(head, fault(actions), claims, sequenced));
            const failed = await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "transfer"), action("tokens", "burn")])));
            expect(failed.message).toBe("host: the transaction about to be sent is not the one that was checked: its actions are not the checked actions");
            expect([vault.request.mock.calls.length, pushed.length, failed.sent]).toEqual([0, 0, undefined]);
        }
    });

    it("WHAT THE VAULT IS HANDED IS THE HASH FOR THE HEAD THAT WAS READ AND THIS TRANSACTION (faults planted in the making): the bare id, the hash of another transaction, a header that names another block, and claims with a budget of 0 are handed to no key", async () => {
        const faults: [(real: Maker, ...args: Parameters<Maker["toSign"]>) => Made, string][] = [
            [(real, ...args) => ({ ...real.toSign(...args), signedHash: real.toSign(...args).id }), "what the key store signed is not this transaction for the block its header names"],
            [(real, head, actions, claims) => ({ ...real.toSign(head, actions, claims, { kept: null }), signedHash: real.toSign(head, actions, claims, { kept: 1_800_000_050 }).signedHash }), "what the key store signed is not this transaction for the block its header names"],
            [
                (real, _head, actions, claims, sequenced) => {
                    // (A true head of the block before: its head's number, its index, its block's number and the
                    // number its block's id begins with are each one less. The header made for it does not name
                    // the block of the head that was read.)
                    const other = PACKED_HEAD.slice();
                    for (const at of [1, 13, 14, 21]) other[at] -= 1;
                    return real.toSign(other, actions, claims, sequenced);
                },
                transactionBytes.NOT_THE_HEADS_BLOCK,
            ],
            [
                (real, ...args) => {
                    const one = real.toSign(...args);
                    const packed = packTransaction(
                        named([{ sender: "alice", ...action("tokens") }]),
                        { expiration: BigInt(HEAD_SECONDS), flags: transactionBytes.SEQUENCED_FLAG, refBlockIndex: THE_HEAD.refBlockIndex, claimBudget: 0 },
                        [OWN_CLAIM],
                    );
                    return { ...one, packed, id: sha256(packed), signedHash: signsFor(packed) };
                },
                "it carries claims and states no budget for their proofs",
            ],
        ];
        for (const [fault, why] of faults) {
            const { supervisor, pushed, state } = supervisorOf("alice");
            state.wrap = faulty(fault);
            const failed = await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])));
            expect(failed.message).toBe(`host: the transaction about to be sent is not signed for the head that was read: ${why}`);
            expect([vault.request.mock.calls.length, pushed.length]).toEqual([0, 0]);
        }
    });

    it("WHAT LEAVES IS HELD TO WHAT WAS CHECKED, claim for claim and proof for proof (faults planted in the record): another signature, a proof added, the record of another transaction: nothing is pushed", async () => {
        const faults: [(real: Maker, packed: Uint8Array, proofs: readonly Uint8Array[]) => Uint8Array, RegExp][] = [
            [(real, packed) => real.signed(packed, [Uint8Array.of(8, 8)]), /its first proof is not the signature the key store made$/],
            [(real, packed, proofs) => real.signed(packed, [...proofs, Uint8Array.of(1)]), /it has 1 claim\(s\) and 2 proof\(s\)$/],
            [(real, _packed, proofs) => real.signed(expected("alice", [action("tokens", "burn")], HEAD_SECONDS, [OWN_CLAIM]), proofs), /its actions are not the checked actions$/],
            [(real, _packed, proofs) => real.signed(expected("alice", [action("tokens")], HEAD_SECONDS + 5, [OWN_CLAIM]), proofs), /what the key store signed is not this transaction for the block its header names$/],
        ];
        for (const [fault, why] of faults) {
            vault.request.mockClear();
            const { supervisor, pushed, state } = supervisorOf("alice");
            state.wrap = (real) => ({ toSign: real.toSign.bind(real), signed: (packed: Uint8Array, proofs: readonly Uint8Array[]) => fault(real, packed, proofs), answered: real.answered.bind(real) }) as unknown as Maker;
            const failed = await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])));
            expect(failed.message).toMatch(why);
            expect(failed.message).toMatch(/^host: /);
            expect([vault.request.mock.calls.length, pushed.length, failed.sent]).toEqual([1, 0, undefined]);
        }
    });

    it("WHERE THE LIBRARY MAKES NO TRANSACTION (the chain's limit for proofs does not cover the key's claim) nothing is signed: the failure is the host's, in the library's words, and the vault is not asked", async () => {
        const { supervisor, pushed } = supervisorOf("alice");
        // (The head as it is, but for its limit: the eight bytes after the block's id and the mark that it is final.)
        const low = PACKED_HEAD.slice();
        low.set([1, 0, 0, 0, 0, 0, 0, 0], 51);
        supervisor.readHead = () => ({ status: 200, body: low });
        expect((await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])))).message).toBe("host: the chain's limit for proofs does not cover one signature: nothing was signed");
        expect([vault.request.mock.calls.length, pushed.length]).toEqual([0, 0]);
    });

    it("WHERE THE MAKER COULD NOT BE LOADED nothing is signed: the failure is the host's, with why; the next submit loads it again", async () => {
        const { supervisor, pushed, state } = supervisorOf("alice");
        const real = supervisor.maker;
        supervisor.maker = async () => Promise.reject(new Error("/transaction-maker.wasm was answered with status 404"));
        expect((await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])))).message).toBe("host: the transaction maker could not be loaded (/transaction-maker.wasm was answered with status 404): nothing was signed");
        expect([vault.request.mock.calls.length, pushed.length, state.makers]).toEqual([0, 0, 0]);
        supervisor.maker = real;
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        expect([vault.request.mock.calls.length, pushed.length, state.makers]).toEqual([1, 1, 1]);
    });

    it("THE PUSH is the request the legacy plugin's was: the record, POSTed to the transact service's `/push_transaction`, to be answered when its block is published, under the user's token for this app; with no token of the user's, under the guest's; with neither, under none", async () => {
        // (The supervisor's own address on the network of these pages: the guest's token goes to this network only.)
        const happy = (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM;
        const was = window.location.href;
        happy.setURL("http://supervisor.psibase.localhost:8080/");
        onTestFinished(() => happy.setURL(was));
        const { supervisor, realPush, state } = supervisorOf("alice");
        const sent: [string, { method: string; headers: Record<string, string>; body: Blob }][] = [];
        vi.stubGlobal("fetch", async (url: string, init: { method: string; headers: Record<string, string>; body: Blob }) => {
            if (!String(url).includes("/push_transaction")) return new Response(NO_MAP, { status: 200, headers: { "Content-Type": "application/json" } });
            sent.push([String(url), init]);
            return new Response(JSON.stringify(APPLIED), { status: 200 });
        });
        supervisor.pushSigned = realPush;
        // (Which id: held where the pushed bytes are at hand, in THE SAME BYTES.)
        expect(await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]))).toEqual({ block: 61, floor: 61, answers: undefined, id: expect.any(Uint8Array) });
        state.token = null;
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        localStorage.setItem("psibase.guest-session.v1", JSON.stringify({ token: "the-guests", guest: "00".repeat(16), exp: 4_000_000_000 }));
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        const request = { "Content-Type": "application/octet-stream", Accept: "application/json" };
        expect(sent.map(([url, init]) => [new URL(url).hostname.split(".")[0], new URL(url).pathname + new URL(url).search, init.method, init.headers])).toEqual([
            ["transact", "/push_transaction?wait_for=block", "POST", { ...request, Authorization: "Bearer a-token" }],
            ["transact", "/push_transaction?wait_for=block", "POST", request],
            ["transact", "/push_transaction?wait_for=block", "POST", { ...request, Authorization: "Bearer the-guests" }],
        ]);
        expect(new Uint8Array(await sent[0][1].body.arrayBuffer())).toEqual(packSignedTransaction(expected("alice", [action("tokens")], HEAD_SECONDS, [OWN_CLAIM]), [SIGNATURE]));
    });

    it("THE KEY'S CLAIM IS HELD TO THE HASHES THE CHECK READ: a key whose checker's hash that reading lacks is not pushed", async () => {
        const { supervisor, pushed } = supervisorOf("alice", { is: "key", key: KEY, verifier: new Uint8Array(32).fill(0x5b) });
        expect((await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])))).message).toMatch(/signs with a claim that is not a key's/);
        expect(pushed).toEqual([]);
    });

    it("AN ACCOUNT THAT SIGNS WITH NO KEY (auth-any): no claim, no proof, and the vault is not asked; with evidence it is refused, as it always was", async () => {
        const { supervisor, pushed } = supervisorOf("alice", { is: "none" });
        await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        expect(pushed).toEqual([packSignedTransaction(expected("alice", [action("tokens")], HEAD_SECONDS, []), [])]);
        expect(vault.request).not.toHaveBeenCalled();
    });

    it("AN ACCOUNT THAT SIGNS ANOTHER WAY is not made a transaction by the host: the legacy `transact` plugin is asked, as before, and the maker is not loaded", async () => {
        const { supervisor, state, transact } = supervisorOf("alice", { is: "other", service: "auth-delg" });
        await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])));
        expect(transact()).toEqual(["start-tx", "add-action", "finish-tx"]);
        expect([state.makers, vault.request.mock.calls.length]).toEqual([0, 0]);
    });

    it("WHERE HOW THE ACCOUNT SIGNS COULD NOT BE READ nothing is checked, read, signed or sent", async () => {
        const { supervisor, pushed, transact } = supervisorOf("alice");
        supervisor.readSigner = async () => {
            throw new Error("host: how alice signs could not be read from the chain: nothing was signed");
        };
        expect((await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])))).message).toBe("host: how alice signs could not be read from the chain: nothing was signed");
        expect([events, pushed, transact(), vault.request.mock.calls]).toEqual([[], [], [], []]);
    });

    it("NO HEAD, NO SIGNATURE: a chain with no head block yet, a node that does not answer, and an answer that is no head each end in their sentence, with the vault not asked", async () => {
        for (const [answer, words] of [
            [{ status: 404 }, "host: the chain has no head block yet: nothing was signed"],
            [{ status: 503 }, "host: the chain's head could not be read (the node answered 503): nothing was signed"],
            [{ status: 200, body: Uint8Array.of(1, 2, 3) }, /^host: the node's answer for the chain's head does not hold together \(.*\): nothing was signed$/],
        ] as const) {
            const { supervisor, pushed } = supervisorOf("alice");
            supervisor.readHead = () => answer;
            expect((await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])))).message).toMatch(words);
            expect([vault.request.mock.calls.length, pushed.length, keptSequence("alice")]).toEqual([0, 0, null]);
        }
    });

    it("refuses when the app is entered as another account or as nobody; and when that changes while the vault is asked, the signature is not sent", async () => {
        for (const user of ["bob", null]) {
            const { supervisor, pushed } = supervisorOf(user);
            expect((await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])))).message).toBe("not-signed-in: this app is no longer entered as alice");
            expect([vault.request.mock.calls.length, pushed.length]).toEqual([0, 0]);
        }
        const { supervisor, pushed, state } = supervisorOf("alice");
        vault.request.mockImplementation(async () => {
            state.user = "bob";
            return { ok: true, value: { signature: SIGNATURE } };
        });
        expect((await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])))).message).toBe("not-signed-in: this app is no longer entered as alice");
        expect([vault.request.mock.calls.length, pushed.length]).toEqual([1, 0]);
    });

    it("A VAULT THAT DOES NOT SIGN: locked, the note is left and the failure says `locked` by its mark; with no key, `no-key`; any other refusal is the vault's words. Nothing is pushed, and the failure is not marked sent", async () => {
        for (const [answer, words, mark] of [
            [{ ok: false, code: "locked", detail: { account: "alice" } }, "needs-user: alice's vault is locked. Use your passkey to unlock it, then try again.", { why: "locked" }],
            [{ ok: false, code: "no-key" }, "needs-user: no key for alice is kept in this browser. Use your passkey to sign in to alice again, then try again.", { why: "no-key" }],
            [{ ok: false, code: "refused", message: "not now" }, "host: not now", undefined],
        ] as const) {
            const { supervisor, pushed } = supervisorOf("alice");
            vault.request.mockResolvedValue(answer);
            const failed = await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])));
            expect([failed.message, keyNeededOf(failed), failed.sent, pushed.length]).toEqual([words, mark, undefined, 0]);
        }
        expect([vault.noteLocked.mock.calls, vault.noteMissing.mock.calls, vault.signIn.mock.calls]).toEqual([[["alice"]], [["alice"]], []]);
    });

    it("THE NODE'S REFUSAL is read by the maker and reaches the person as `chain: <the service's words>`, with the refusal on the failure and the mark that it was sent: as the body of a status 500, and as `refusal` of a reply", async () => {
        const refusal = { cause: "service", error: { trxId: TRX, actionIndex: 0, service: "tokens", method: "transfer", bytes: "0102" }, text: "insufficient balance" };
        for (const answer of [
            { status: 500, body: refusal },
            { status: 200, body: { level: "none", outcome: "trial_failed", id: TRX, refusal } },
        ]) {
            const { supervisor, pushed } = supervisorOf("alice", undefined, [answer]);
            const failed = await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])));
            expect(failed.message).toBe("chain: insufficient balance");
            expect(failed.refusal).toEqual({ cause: "service", trxId: hexBytes(TRX), actionIndex: 0, service: "tokens", method: "transfer", bytes: Uint8Array.of(1, 2), text: "insufficient balance" });
            expect([failed.sent, pushed.length, vault.request.mock.calls.length]).toEqual([true, 1, 1]);
            vault.request.mockClear();
        }
    });

    it("A TRANSACTION THAT IS NOT KNOWN TO BE IN A BLOCK is not a success: a reply at another level, one that expired, an answer that cannot be read, and a node that does not answer each end in their sentence, marked sent", async () => {
        for (const [answer, words] of [
            [{ status: 200, body: { level: "speculative", outcome: "ok", id: TRX } }, "chain: The node answered at the level `speculative`: the transaction is not known to be in a block."],
            [{ status: 200, body: { level: "none", outcome: "expired", id: TRX } }, "chain: The transaction expired before it was in a block."],
            [{ status: 200, body: "not a reply" }, /^chain: The reply to the transaction could not be read: /],
            [{ status: 500, body: "" }, "chain: The node refused the transaction, and its answer could not be read: the answer is empty"],
            [{ status: 404, body: "no such path" }, "chain: The node answered the transaction with status 404: no such path"],
        ] as const) {
            const { supervisor } = supervisorOf("alice", undefined, [answer]);
            const failed = await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])));
            expect(failed.message).toMatch(words);
            expect(failed.sent).toBe(true);
        }
        const { supervisor } = supervisorOf("alice");
        supervisor.pushSigned = async () => {
            throw new TypeError("Failed to fetch");
        };
        const failed = await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])));
        expect([failed.message, failed.sent]).toEqual(["host: the node did not answer the transaction (Failed to fetch): nothing is known of it", true]);
    });

    describe("a refusal of the sequence", () => {
        const used = (last: number) => ({ status: 500, body: { cause: "service", error: { trxId: TRX, actionIndex: 0, service: "accounts", method: "x", bytes: "" }, text: `transaction sequence ${HEAD_SECONDS} is not above the last of alice, ${last}: it was used` } });
        /** The chain's last sequence of the account, as the accounts service answers it (undefined: it does not). */
        const chainSays = (last: number | undefined) => {
            const asked: string[] = [];
            vi.stubGlobal(
                "fetch",
                vi.fn(async (_url: string, init?: { body?: unknown }) => {
                    // (The supervisor asks other things of the node too: only this one is the sequence's.)
                    if (!String(init?.body ?? "").includes("txSequence")) return new Response(NO_MAP, { status: 200, headers: { "Content-Type": "application/json" } });
                    asked.push(String(init?.body));
                    return new Response(JSON.stringify({ data: { getAccount: { txSequence: last } } }), { status: last === undefined ? 500 : 200 });
                }),
            );
            return asked;
        };

        it("is signed again ONCE, as a new signing: the check answers again, the head is read again, the vault signs another hash, and the second push is above the account's last sequence as the chain holds it; the submit ends well, and THE ID IT ANSWERS IS OF THE TRANSACTION THAT WAS PUSHED LAST, the one that was applied", async () => {
            const asked = chainSays(HEAD_SECONDS + 30);
            const debugged = vi.spyOn(console, "debug");
            const { supervisor, pushed } = supervisorOf("alice", undefined, [used(HEAD_SECONDS + 7), { status: 200, body: APPLIED }]);
            const done = await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
            // (The first push was another transaction, with another sequence and so another id: its id is nobody's.)
            expect(done).toEqual({ block: 61, floor: 61, answers: undefined, id: idOfPushed(pushed[1]) });
            expect(events).toEqual(["signer", "check", "head", "vault", "push", "check", "head", "vault", "push"]);
            expect(asked).toEqual(['query { getAccount(accountName: "alice") { txSequence } }']);
            expect(debugged.mock.calls.filter((call) => String(call[0]).includes("signed elsewhere; it is signed again")).length).toBe(1);
            expect(pushed.map((signed) => Number(taposOf(signedOf(signed).transaction).expiration))).toEqual([HEAD_SECONDS, HEAD_SECONDS + 31]);
            expect(pushed[1]).toEqual(packSignedTransaction(expected("alice", [action("tokens")], HEAD_SECONDS + 31, [OWN_CLAIM]), [SIGNATURE]));
            expect(vault.request.mock.calls.map((call) => (call[2] as { digest: Uint8Array }).digest)).toEqual(pushed.map((signed) => signsFor(signedOf(signed).transaction)));
        });

        it("where the chain's last could not be read, the next is above the last the refusal names", async () => {
            chainSays(undefined);
            const { supervisor, pushed } = supervisorOf("alice", undefined, [used(HEAD_SECONDS + 7), { status: 200, body: APPLIED }]);
            await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
            expect(Number(taposOf(signedOf(pushed[1]).transaction).expiration)).toBe(HEAD_SECONDS + 8);
        });

        it("where neither the chain nor the refusal names the account's last, what this browser signed is not lowered: the next is one above it", async () => {
            chainSays(undefined);
            const later = { status: 200, body: { level: "none", outcome: "failed", id: TRX, error: "A later transaction of this account was applied" } };
            const { supervisor, pushed } = supervisorOf("alice", undefined, [later, { status: 200, body: APPLIED }]);
            await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
            expect(pushed.map((signed) => Number(taposOf(signedOf(signed).transaction).expiration))).toEqual([HEAD_SECONDS, HEAD_SECONDS + 1]);
        });

        it("refused for its sequence a second time, it is not signed a third time: the person reads the sentence, and the failure is marked sent", async () => {
            chainSays(HEAD_SECONDS + 30);
            const debugged = vi.spyOn(console, "debug");
            const { supervisor, pushed } = supervisorOf("alice", undefined, [used(HEAD_SECONDS + 7)]);
            const failed = await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])));
            expect(debugged.mock.calls.filter((call) => String(call[0]).includes("signed elsewhere; it is signed again")).length).toBe(1);
            expect([failed.message, failed.sent, pushed.length, vault.request.mock.calls.length]).toEqual(["chain: Another transaction of alice was signed elsewhere a moment ago: try again.", true, 2, 2]);
        });
    });

    describe("EVIDENCE (a plugin's `submit_with`)", () => {
        const BRIDGE = "http://bridge.psibase.localhost:8080";
        const hashOf = (account: string) => hex(sha256(new TextEncoder().encode(`the code of ${account}`))).toUpperCase();
        /** The chain, as the check's requests see it (host/verifiers.ts, host/key-ids.ts): `own` owns the app `bridge` and installed a package that lists it with `bridgev`. */
        const chain = () =>
            vi.stubGlobal(
                "fetch",
                vi.fn(async (_url: string, init?: { body?: unknown }) => {
                    const body = typeof init?.body === "string" ? init.body : "";
                    const one = body.includes("getAccount(") ? { authService: "auth-delg" } : { owner: "own" };
                    const named = /\((?:accountName|account): "([^"]+)"\)/.exec(body)?.[1] ?? "";
                    const data = body.includes("code(account:")
                        ? { code: { codeHash: hashOf(named), vmType: 0 } }
                        : body.includes("installed(")
                          ? { installed: { edges: [{ node: { owner: "own", accounts: ["bridge", "bridgev"], services: ["bridge", "bridgev"] } }], pageInfo: { hasNextPage: false, endCursor: "" } } }
                          : body.includes("a0:")
                            ? { a0: one }
                            : body.includes("getAccount(")
                              ? { getAccount: one }
                              : { owner: one };
                    return { ok: true, json: async () => ({ data: { depsFor: null } }), text: async () => JSON.stringify({ data }) };
                }),
            );
        const evidence: Evidence[] = [
            { verifyService: accountNumber("bridgev")!, claim: Uint8Array.of(1), proof: Uint8Array.of(2, 3), by: accountNumber("bridge")! },
            { verifyService: accountNumber("bridge")!, claim: Uint8Array.of(4, 5), proof: Uint8Array.of(6), by: accountNumber("bridge")! },
        ];
        const deposit = [action("bridge", "deposit")];
        const claims = [OWN_CLAIM, { verifier: hexBytes(hashOf("bridgev")), data: Uint8Array.of(1) }, { verifier: hexBytes(hashOf("bridge")), data: Uint8Array.of(4, 5) }];

        it("stands after the key's claim, piece by piece in the plugin's order, each with the hash of the code its account holds, which the host read; the budget counts every claim; the proofs follow the signature. Byte for byte the signer's transaction", async () => {
            chain();
            const { supervisor, pushed } = supervisorOf("alice");
            await supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence }));
            const packed = expected("alice", deposit, HEAD_SECONDS, claims);
            expect(pushed).toEqual([packSignedTransaction(packed, [SIGNATURE, Uint8Array.of(2, 3), Uint8Array.of(6)])]);
            expect(claimsOf(packed)).toHaveLength(3);
            expect(actionsOf(packed)).toHaveLength(1);
        });

        it("(a fault planted in the making) a claim changed, dropped or put before the key's is not what was checked: nothing is pushed", async () => {
            const faults: ((claims: Parameters<Maker["toSign"]>[2]) => Parameters<Maker["toSign"]>[2])[] = [
                (c) => [c[0], { ...c[1], data: Uint8Array.of(8) }, c[2]],
                (c) => [c[0], c[1]],
                (c) => [c[1], c[0], c[2]],
                (c) => [c[0], { ...c[1], verifier: new Uint8Array(32).fill(1) }, c[2]],
            ];
            for (const fault of faults) {
                chain();
                const { supervisor, pushed, state } = supervisorOf("alice");
                state.wrap = faulty((real, head, actions, c, sequenced) => real.toSign(head, actions, fault(c), sequenced));
                const failed = await failure(supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence })));
                expect(failed.message).toMatch(/^host: the transaction about to be sent is not the one that was checked: /);
                expect(pushed).toEqual([]);
            }
        });

        it("an account that signs with no key sends no evidence: it would stand at claim 0. Refused where the bytes would leave, with the vault not asked", async () => {
            chain();
            const { supervisor, pushed } = supervisorOf("alice", { is: "none" });
            expect((await failure(supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence })))).message).toMatch(/an account whose auth service asks for no key sends no evidence through the host$/);
            expect([pushed.length, vault.request.mock.calls.length]).toEqual([0, 0]);
        });

        it("more than the signer's bound is refused before anything is read or signed, in the same words as before", async () => {
            chain();
            const { supervisor, pushed } = supervisorOf("alice");
            const big: Evidence[] = [{ verifyService: accountNumber("bridgev")!, claim: Uint8Array.of(1), proof: new Uint8Array(262_145), by: accountNumber("bridge")! }];
            expect((await failure(supervisor.hostSubmit(BRIDGE, "alice", tx(deposit, { evidence: big })))).message).toMatch(/^host: evidence: a proof of 262145 bytes is more than /);
            expect([events.includes("head"), pushed.length, vault.request.mock.calls.length]).toEqual([false, 0, 0]);
        });
    });

    it("THE BLOCK AND WHAT THE ACTIONS ANSWERED are read from the node's reply, as for every client plugin's transaction; a reply that names no block says none (the transaction's id is the host's own word, and is said all the same)", async () => {
        const noBlock = supervisorOf("alice", undefined, [{ status: 200, body: { level: "block", outcome: "ok", id: TRX } }]);
        const done = await noBlock.supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")]));
        expect(done).toEqual({ block: 0, floor: 0, answers: undefined, id: idOfPushed(noBlock.pushed[0]) });
    });

    it("NOTHING IS LEFT when the submit is over, done or failed: no host transaction is open, and a later submit is its own", async () => {
        const { supervisor, pushed } = supervisorOf("alice", undefined, [{ status: 500, body: "refused" }, { status: 200, body: APPLIED }]);
        await failure(supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens")])));
        expect((supervisor as unknown as { hostTx?: unknown }).hostTx).toBeUndefined();
        const later = await supervisor.hostSubmit(ORIGIN, "alice", tx([action("tokens", "burn")]));
        expect(later).toEqual({ block: 61, floor: 61, answers: undefined, id: idOfPushed(pushed[1]) });
        expect((supervisor as unknown as { hostTx?: unknown }).hostTx).toBeUndefined();
        expect(pushed.map((signed) => actionsOf(signedOf(signed).transaction)[0].method)).toEqual([methodNumber("transfer"), methodNumber("burn")]);
    });
});

// EVERY SEND OF THE BROKER'S FILE (rust/psibase_broker/tests/data/packed-submits.json, section `submits`; read, not
// copied: a number is decimal digits in a string there, and bytes are hex). The sends are of many apps at once, and
// THE CHECK has its own tests for which of them it lets pass: here the check's answer is stood in for (each send as
// alice's own, checked), and what is held is the making. `hostMakes` is the function that makes, has signed and pushes
// (host/host-makes.ts): the real maker, this file's head and key.
type Send = { name: string; actions: { service: string; method: string; data: string }[]; evidence: { verifyService: string; claim: string; proof: string }[] | null };
const SENDS = (JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../rust/psibase_broker/tests/data/packed-submits.json"), "utf8")) as { submits: Send[] }).submits;

describe.skipIf(!makerBuilt)("THE SAME BYTES FOR EVERY SEND OF THE BROKER'S FILE: what the host has signed and pushes of a checked send is, byte for byte, the transaction the TypeScript packers pack of it", () => {
    const ALICE = accountNumber("alice")!;
    /** The hash of the code a piece's verify service holds, as a check read it (made up: another for each piece). */
    const codeOf = (place: number) => new Uint8Array(32).fill(0x70 + place);
    /** What the check answers for a send: its actions as alice's, by their numbers, and its evidence with the hashes it read. */
    const checkedOf = (send: Send): Checked => ({
        branch: "own",
        actions: send.actions.map((a) => ({ sender: ALICE, service: BigInt(a.service), method: BigInt(a.method), data: hexBytes(a.data) })),
        evidence: (send.evidence ?? []).map((piece, place) => ({ verifyService: BigInt(piece.verifyService), claim: { verifier: codeOf(place), data: hexBytes(piece.claim) }, proof: hexBytes(piece.proof) })),
        keyHashes: [hashText(KEY_CHECKER)],
    });

    it("each send: its actions by their numbers (a service and a method numbered by a hash, a service with a number after its name, arguments of zeros and of no bytes), the key's claim and then the evidence's, the signature and then the proofs; and the id the making answers is the hash of that transaction", async () => {
        const maker = await realMaker();
        // (The cases this test is about are in what is walked.)
        expect(SENDS.map((s) => s.name)).toEqual(expect.arrayContaining(["own-no-evidence", "evidence-and-own", "hashed-service-and-hashed-method", "numbered-service", "arguments-with-zeros-and-none"]));
        for (const send of SENDS) {
            const checked = checkedOf(send);
            const pushed: Uint8Array[] = [];
            const done = await hostMakes(
                "alice",
                { is: "key", key: KEY, verifier: KEY_CHECKER },
                {
                    maker,
                    check: async () => checked,
                    readHead: () => ({ status: 200, body: PACKED_HEAD }),
                    now: () => 0,
                    kept: () => null,
                    keep: () => undefined,
                    raise: () => undefined,
                    locked: (run) => run(),
                    sign: async () => SIGNATURE,
                    entered: () => true,
                    push: async (signed) => (pushed.push(signed), { status: 200, body: JSON.stringify(APPLIED) }),
                    chainLast: async () => undefined,
                    publishing: () => undefined,
                    again: () => undefined,
                },
            );
            const claims = [OWN_CLAIM, ...checked.evidence.map((piece) => piece.claim)];
            const packed = packTransaction(
                checked.actions,
                { expiration: BigInt(HEAD_SECONDS), flags: transactionBytes.SEQUENCED_FLAG, refBlockIndex: THE_HEAD.refBlockIndex, claimBudget: transactionBytes.signatureBudget(THE_HEAD.claimGasLimit, THE_HEAD.claimGasSetup, claims.length)! },
                claims,
            );
            expect(pushed, send.name).toEqual([packSignedTransaction(packed, [SIGNATURE, ...checked.evidence.map((piece) => piece.proof)])]);
            expect(done.id, send.name).toEqual(idOf(packed));
        }
    });
});
