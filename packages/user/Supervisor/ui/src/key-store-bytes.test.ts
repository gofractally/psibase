// `host:crypto`'s way to the vault's key store (supervisor.ts `sign`, `deleteKey`, `importKey`): WHAT THE VAULT'S
// FRAME IS HANDED IS BYTES, copies of what the plugin handed in; what it answers is read as bytes; and work that
// needs no answer is sent once for one key and once for each other key.
import { Supervisor } from "@/supervisor";
import { generateKeyPairSync } from "node:crypto";
import { runInNewContext } from "node:vm";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins() {}
        async processPlugins() {}
        async awaitReady() {}
    },
}));
// The vault is another origin's frame: what it is handed is written down here, and nothing leaves this process.
const vault = vi.hoisted(() => ({ request: vi.fn() }));
vi.mock("./vault-client", () => ({
    vaultRequest: vault.request,
    vaultPage: (account: string) => `https://vault.psibase.localhost/#${account}`,
}));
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

// Two public keys (DER SubjectPublicKeyInfo of secp256k1, compressed: the curve's generator and its double) and a digest.
const spki = (point: string) => Uint8Array.from(("3036301006072a8648ce3d020106052b8104000a032200" + point).match(/../g)!.map((b) => parseInt(b, 16)));
const KEY = spki("0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798");
const OTHER_KEY = spki("02c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5");
const DIGEST = Uint8Array.from({ length: 32 }, (_, at) => at + 1);
const SIGNATURE = Uint8Array.from({ length: 64 }, (_, at) => 0xa0 + (at % 16));

type Signal = { name?: string; key: string; service: string; account: string; request: unknown };
/** `sign` where the vault has not answered yet: the call is cut off, and what the vault is to be asked is on what it threw. */
const cutOff = (supervisor: Supervisor, digest: Uint8Array, key: Uint8Array): Signal => {
    try {
        supervisor.sign(digest, key);
    } catch (e) {
        if ((e as Signal).name === "VaultSignal") return e as Signal;
        throw e;
    }
    throw new Error("`sign` answered without the vault");
};
/** `sign` made again with the vault's answer there for it, as the call is made again once the vault answered. */
const signedWith = (answer: unknown): Uint8Array => {
    const supervisor = new Supervisor();
    const signal = cutOff(supervisor, DIGEST, KEY);
    (supervisor as unknown as { vaultAnswers: Map<string, unknown> }).vaultAnswers.set(signal.key, answer);
    return supervisor.sign(DIGEST, KEY);
};

describe("`sign`: the vault's frame is handed bytes and answers bytes", () => {
    it("THE DIGEST AND THE KEY ARE BYTES in what the vault is asked, as Supervisor's own `host`; no text is made of them for the message", () => {
        const signal = cutOff(new Supervisor(), DIGEST, KEY);
        // THE FAULT: the hex of either in its place.
        expect([signal.service, signal.account, signal.request]).toEqual(["host", "host", { op: "ks/sign", digest: DIGEST, publicKey: KEY }]);
    });

    it("COPIES, MADE WHEN `sign` IS CALLED: what the plugin does with its own arrays afterwards changes nothing of what the vault is asked", () => {
        const [digest, key] = [DIGEST.slice(), KEY.slice()];
        const signal = cutOff(new Supervisor(), digest, key);
        digest.fill(0);
        key.fill(0);
        // THE FAULT: the plugin's own array handed on.
        expect(signal.request).toEqual({ op: "ks/sign", digest: DIGEST, publicKey: KEY });
    });

    it("the answer is kept under what was asked: another digest, or another key, is another question", () => {
        const supervisor = new Supervisor();
        const names = [cutOff(supervisor, DIGEST, KEY), cutOff(supervisor, DIGEST.slice(), KEY.slice()), cutOff(supervisor, DIGEST.map((b) => b ^ 1), KEY), cutOff(supervisor, DIGEST, OTHER_KEY)].map((signal) => signal.key);
        expect([names[0] === names[1], new Set(names).size]).toEqual([true, 3]);
    });

    it("THE SIGNATURE IS THE ANSWER'S 64 BYTES, in an array of its own: also where they are cut out of a larger buffer, and where the array is another window's", () => {
        expect(signedWith({ ok: true, value: { signature: SIGNATURE } })).toEqual(SIGNATURE);
        expect(signedWith({ ok: true, value: { signature: Uint8Array.of(9, ...SIGNATURE, 9).subarray(1, 65) } })).toEqual(SIGNATURE);
        // (An array made in another realm, as an answer is that the page above this frame heard: `instanceof` says no of it.)
        const elsewhere = runInNewContext("Uint8Array.from({ length: 64 }, (_, at) => 0xa0 + (at % 16))") as Uint8Array;
        expect(elsewhere instanceof Uint8Array).toBe(false);
        const read = signedWith({ ok: true, value: { signature: elsewhere } });
        // THE FAULT: a reader that asks `instanceof`. (What is handed to the plugin is an array of this window.)
        expect([read instanceof Uint8Array, read]).toEqual([true, SIGNATURE]);
    });

    it("TEXT WHERE THE SIGNATURE BELONGS IS NOT UNDERSTOOD, and neither is another size, a list of numbers, an ArrayBuffer or nothing: said in words, and no signature is handed to the plugin", () => {
        const hex = Array.from(SIGNATURE, (b) => b.toString(16).padStart(2, "0")).join("");
        for (const signature of [hex, SIGNATURE.subarray(1), Uint8Array.of(...SIGNATURE, 0), Array.from(SIGNATURE), SIGNATURE.buffer, undefined]) {
            // THE FAULTS: a reader that makes bytes of the text; one that holds the bytes to no size.
            expect(() => signedWith({ ok: true, value: { signature } }), Object.prototype.toString.call(signature)).toThrow(/^The vault's answer was not understood \(the signature is [^)]+\)\. Load the page again\.$/);
        }
        // (The words say what came, never the value.)
        expect(() => signedWith({ ok: true, value: { signature: hex } })).toThrow("The vault's answer was not understood (the signature is text: it is sent as 64 bytes). Load the page again.");
        expect(() => signedWith({ ok: true, value: null })).toThrow(/not understood/);
    });
});

describe("what needs no answer in the plugin's hand (`delete-key`, `import-key`)", () => {
    beforeEach(() => {
        vault.request.mockReset();
        vault.request.mockResolvedValue({ ok: true, value: {} });
    });
    afterEach(() => vi.restoreAllMocks());

    it("TWO DIFFERENT KEYS IN ONE CALL ARE BOTH SENT, each as its bytes; the same key again is not sent twice", () => {
        const supervisor = new Supervisor();
        supervisor.deleteKey(KEY);
        supervisor.deleteKey(OTHER_KEY);
        supervisor.deleteKey(KEY.slice());
        // THE FAULT: the work is named by the operation alone (the second key is not sent).
        expect(vault.request.mock.calls).toEqual([
            ["host", "host", { op: "ks/delete", publicKey: KEY }],
            ["host", "host", { op: "ks/delete", publicKey: OTHER_KEY }],
        ]);
    });

    it("the key's bytes are A COPY, made when `delete-key` is called: the message leaves later, and the plugin's own array may be another's by then", () => {
        const supervisor = new Supervisor();
        const handed = KEY.slice();
        supervisor.deleteKey(handed);
        handed.fill(0);
        // THE FAULT: the plugin's own array handed on.
        expect(vault.request.mock.calls.map((call) => (call[2] as { publicKey: Uint8Array }).publicKey)).toEqual([KEY]);
    });

    it("two different keys handed in (`import-key`) are both sent, each as its PEM text; the same one again is not sent twice; and a key to delete is not taken for a key to keep", () => {
        // (Two keys made here for this case alone. What was sent is told by WHICH of the two it is: no key's text is in what a failure prints.)
        const pems = [0, 1].map(() => generateKeyPairSync("ec", { namedCurve: "secp256k1" }).privateKey.export({ format: "pem", type: "pkcs8" }) as string);
        const supervisor = new Supervisor();
        supervisor.importKey(pems[0]);
        supervisor.importKey(pems[1]);
        supervisor.importKey(pems[0]);
        supervisor.deleteKey(KEY);
        const sent = vault.request.mock.calls.map((call) => call[2] as { op: string; privateKey?: unknown; publicKey?: unknown });
        expect(sent.map((request) => [request.op, pems.indexOf(request.privateKey as string), request.publicKey === undefined ? "" : "a key"])).toEqual([
            ["ks/import", 0, ""],
            ["ks/import", 1, ""],
            ["ks/delete", -1, "a key"],
        ]);
    });
});
