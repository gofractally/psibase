// THE OLDER PLUGIN INTERFACE'S WAY TO THE VAULT (`host:vault`; supervisor.ts `vaultCall`): its request and its answer
// are JSON text with bytes as hex, and THE TEXT ENDS HERE. What the vault's frame is asked holds a wallet's bytes as
// bytes, and the bytes it answers are made hex before the JSON is written.
import { Supervisor } from "@/supervisor";
import { runInNewContext } from "node:vm";
import { describe, expect, it, vi } from "vitest";

vi.mock("./plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins() {}
        async processPlugins() {}
        async awaitReady() {}
    },
}));
// The vault is another origin's frame: nothing leaves this process.
vi.mock("./vault-client", () => ({
    vaultRequest: vi.fn(),
    vaultPage: (account: string) => `https://vault.example/#${account}`,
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

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
/** `size` bytes that are all different from their neighbours, from `first`. */
const run = (size: number, first = 1) => Uint8Array.from({ length: size }, (_, at) => (first + at) & 0xff);
const KEY = { seed: "bitcoin", suite: "bip39-bip32-k1-v1", path: [2147483732, 0, 5] };
const DIGEST = run(32, 0xa1);
const TWEAK = run(32, 0x4b);
const EXPECTED = run(33, 0xc0);

type Signal = { name?: string; key: string; service: string; account: string; request: unknown };
/**
 * The app `btc`'s plugin calls `host:vault` with `request`, signed in as bob. `first`: the call where the vault has
 * not answered (it is cut off, and what the vault is to be asked is on what it threw; or it is answered at once, in
 * JSON). `answered`: the call made again with the vault's answer there for it, as it is once the vault answered.
 */
const called = (request: unknown) => {
    const supervisor = new Supervisor();
    const inner = supervisor as unknown as { context: unknown; supervisorCall: () => unknown; vaultAnswers: Map<string, unknown> };
    inner.context = { stack: { peek: () => ({ service: "btc" }) } };
    inner.supervisorCall = () => "bob";
    const json = JSON.stringify(request);
    const first = (): Signal | { said: unknown } => {
        try {
            return { said: JSON.parse(supervisor.vaultCall(json)) };
        } catch (e) {
            if ((e as Signal).name === "VaultSignal") return e as Signal;
            throw e;
        }
    };
    const answered = (answer: unknown): unknown => {
        const signal = first();
        if ("said" in signal) throw new Error("the call was answered without the vault");
        inner.vaultAnswers.set(signal.key, answer);
        return JSON.parse(supervisor.vaultCall(json));
    };
    return { first, answered };
};
/** What the vault's frame is to be asked for `request`. */
const asked = (request: unknown) => {
    const signal = called(request).first();
    if ("said" in signal) throw new Error(`answered without the vault: ${JSON.stringify(signal.said)}`);
    return signal;
};

/** A signing request with every byte member a wallet's request has. `as`: how a byte member is written. */
const signing = (as: (bytes: Uint8Array) => unknown) => ({
    op: "sign",
    items: [
        { kind: "ecdsa", key: { ...KEY, tweak: as(TWEAK), expected: as(EXPECTED) }, digest: as(DIGEST) },
        { kind: "schnorr", key: KEY, message: as(DIGEST) },
    ],
});

describe("a wallet's request through `host:vault`: what the vault's frame is asked", () => {
    it.each([
        ["small letters", hex],
        ["capital letters", (bytes: Uint8Array) => hex(bytes).toUpperCase()],
    ])("HOLDS ITS BYTES AS BYTES, made of the JSON's hex in %s: what is signed, a tweak, the expected key; for the app whose plugin called and the account signed in", (_case, as) => {
        const signal = asked(signing(as));
        // THE FAULT: the request goes on as the JSON had it, its hex as text.
        expect([signal.service, signal.account, signal.request]).toEqual(["btc", "bob", signing((bytes) => bytes)]);
        expect(asked({ op: "public-key", key: { ...KEY, expected: as(EXPECTED) } }).request).toEqual({ op: "public-key", key: { ...KEY, expected: EXPECTED } });
        expect(asked({ op: "extended-public", key: KEY }).request).toEqual({ op: "extended-public", key: KEY });
    });

    it("HEX THAT IS NOT THE MEMBER'S IS ANSWERED `invalid-input` AT ONCE, in words that name the member and never repeat it: the vault is not asked", () => {
        const digest = (value: unknown) => called({ op: "sign", items: [{ kind: "ecdsa", key: KEY, digest: value }] }).first();
        const words = { said: { ok: false, code: "invalid-input", message: "items[0].digest: a digest is hex text, two digits a byte, of 32 bytes" } };
        // THE FAULTS: the request is passed on for the vault to refuse; bytes are made of a list of numbers.
        for (const not of [hex(DIGEST).slice(2), `${hex(DIGEST)}00`, hex(DIGEST).slice(1), `zz${hex(DIGEST).slice(2)}`, Array.from(DIGEST), 7]) expect(digest(not)).toEqual(words);
        expect(called({ op: "public-key", key: { ...KEY, tweak: "0a" } }).first()).toEqual({ said: { ok: false, code: "invalid-input", message: "key.tweak: a tweak is hex text, two digits a byte, of 32 bytes" } });
    });

    it("ONLY A WALLET'S THREE REQUESTS ARE TURNED: a key store's request written in this interface's text goes on as it came, text, for the vault to refuse", () => {
        const sign = { op: "ks/sign", digest: hex(DIGEST), publicKey: hex(run(88)) };
        expect(asked(sign).request).toEqual(sign);
        const own = { op: "ks/own", account: "bob", app: "btc", request: signing(hex) };
        expect(asked(own).request).toEqual(own);
        expect(asked({ op: "list-imported" }).request).toEqual({ op: "list-imported" });
    });
});

describe("a wallet's request through `host:vault`: what the plugin is answered", () => {
    const signatures = [run(64, 3), run(64, 90)];

    it("THE VAULT'S BYTES ARE WRITTEN AS THEIR HEX IN SMALL LETTERS: each signature, the public key; what is no bytes is written as it is", () => {
        // THE FAULT: the answer is written as JSON as it was kept (a typed array becomes a list of its indices).
        expect(called(signing(hex)).answered({ ok: true, value: { signatures } })).toEqual({ ok: true, value: { signatures: signatures.map(hex) } });
        expect(called({ op: "public-key", key: KEY }).answered({ ok: true, value: { publicKey: EXPECTED } })).toEqual({ ok: true, value: { publicKey: hex(EXPECTED) } });
        expect(called({ op: "extended-public", key: KEY }).answered({ ok: true, value: { extendedPublic: "xpub6C" } })).toEqual({ ok: true, value: { extendedPublic: "xpub6C" } });
        expect(called({ op: "list-imported" }).answered({ ok: true, value: { names: ["imported/1"] } })).toEqual({ ok: true, value: { names: ["imported/1"] } });
    });

    it("bytes cut out of a larger buffer are written as their own hex and nothing of their neighbours; bytes of another window are read by what they are", () => {
        const larger = Uint8Array.of(0xee, 0xee, ...EXPECTED, 0xee);
        expect(called({ op: "public-key", key: KEY }).answered({ ok: true, value: { publicKey: larger.subarray(2, 35) } })).toEqual({ ok: true, value: { publicKey: hex(EXPECTED) } });
        const elsewhere = runInNewContext("Uint8Array.from({ length: 33 }, (_, at) => (0xc0 + at) & 0xff)") as Uint8Array;
        expect(elsewhere instanceof Uint8Array).toBe(false);
        expect(called({ op: "public-key", key: KEY }).answered({ ok: true, value: { publicKey: elsewhere } })).toEqual({ ok: true, value: { publicKey: hex(EXPECTED) } });
    });

    it("TEXT WHERE BYTES BELONG IN THE VAULT'S ANSWER IS NOT CONVERTED, and neither are bytes of another size: the member is left out", () => {
        for (const bad of [signatures.map(hex), [signatures[0], signatures[1].subarray(1)], [signatures[0], hex(signatures[1])]]) expect(called(signing(hex)).answered({ ok: true, value: { signatures: bad } })).toEqual({ ok: true, value: {} });
        for (const bad of [hex(EXPECTED), EXPECTED.subarray(1)]) expect(called({ op: "public-key", key: KEY }).answered({ ok: true, value: { publicKey: bad } })).toEqual({ ok: true, value: {} });
    });

    it("A REFUSAL OF THE VAULT'S IS WRITTEN AS IT CAME; and the state goes with the account and its vault's page", () => {
        const refusal = { ok: false, code: "expected-public-key-mismatch", message: "the key is not the one that was expected" };
        expect(called(signing(hex)).answered(refusal)).toEqual(refusal);
        expect(called({ op: "status" }).answered({ ok: true, value: { state: "unlocked" } })).toEqual({ ok: true, value: { state: "unlocked", account: "bob", page: "https://vault.example/#bob" } });
    });
});
