// Claiming an account the boot left without a key (claim.ts;
// gofractally/psibase#2529). The opener is a stand-in window; the channel
// to it is the page's own (invite.ts `openChannel`), so who is answered
// and what is posted are the page's doing. Each test names the fault it
// is there to catch.
import { secp256k1 } from "@noble/curves/secp256k1";
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, concatBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { accountNumber, rootFrom } from "./account-keys";
import { CLAIM_TAG, type ClaimSteps, NO_ANSWER, WORDS, adminOrigin, claimKeys, readClaimOutcome, readStanding, runClaim } from "./claim";
import { openChannel } from "./invite";

const ROOT = "psibase.example";
const ADMIN = "https://x-admin.psibase.example";
const CHAIN = new Uint8Array(32).fill(0x5c);
const PRF = new Uint8Array(32).fill(0x11);

// ---- The derivation, written out again from its definition
// (account-keys.ts header; gofractally/psibase#2275 section 4), apart from
// the page's code: suite 2, owner number 0, active number 0.
const u32le = (v: number) => Uint8Array.of(v & 0xff, (v >>> 8) & 0xff, (v >>> 16) & 0xff, (v >>> 24) & 0xff);
const u64le = (v: bigint) => {
    const b = new Uint8Array(8);
    new DataView(b.buffer).setBigUint64(0, v, true);
    return b;
};
const H = (chain: Uint8Array, purpose: number, ...fields: Uint8Array[]) => sha256(concatBytes(u32le(2), Uint8Array.of(purpose), chain, ...fields));
const scalar = (chain: Uint8Array, purpose: number, ...fields: Uint8Array[]) => {
    for (let counter = 0; ; ++counter) {
        const candidate = H(chain, purpose, ...fields, Uint8Array.of(counter));
        const d = BigInt("0x" + bytesToHex(candidate));
        if (d >= 1n && d < secp256k1.CURVE.n) return candidate;
    }
};
// DER SubjectPublicKeyInfo of a secp256k1 point, compressed (as the chain's keys are written)
const SPKI_K1 = "3036301006072a8648ce3d020106052b8104000a032200";
const spki = (secret: Uint8Array) => SPKI_K1 + bytesToHex(secp256k1.getPublicKey(secret, true));
const expected = (chain: Uint8Array, prf: Uint8Array, name: string) => {
    const root = H(chain, 1, prf);
    const n = u64le(accountNumber(name));
    const owner = scalar(chain, 3, root, n, u64le(0n));
    const active = scalar(chain, 4, owner, n, u64le(0n));
    return { root, owner, active, keys: { owner: { key: spki(owner), seq: "0" }, active: { key: spki(active), seq: "0" } } };
};

// ---- A window with an opener
type Posted = { data: Record<string, unknown>; to: string };
const world = (answers: (posted: Posted) => { from: string; data: object } | undefined) => {
    const listeners: ((event: { origin: string; source: unknown; data: unknown }) => void)[] = [];
    const posted: Posted[] = [];
    const opener = {
        postMessage: (data: Record<string, unknown>, to: string) => {
            posted.push({ data, to });
            const answer = answers({ data, to });
            if (answer) queueMicrotask(() => listeners.forEach((l) => l({ origin: answer.from, source: opener, data: { [CLAIM_TAG]: 1, n: data.n, ...answer.data } })));
        },
    };
    vi.stubGlobal("window", { addEventListener: (_: string, l: (typeof listeners)[0]) => listeners.push(l) });
    const via = openChannel(adminOrigin(ROOT, "https:"), opener as unknown as Window, CLAIM_TAG);
    return { posted, via, opener, listeners };
};

const steps = (via: ClaimSteps<{ chainId: Uint8Array; root: Uint8Array }>["via"], over: Partial<ClaimSteps<{ chainId: Uint8Array; root: Uint8Array }>> = {}) => {
    const log: string[] = [];
    const all: ClaimSteps<{ chainId: Uint8Array; root: Uint8Array }> = {
        account: "danpro",
        network: ROOT,
        via,
        framed: false,
        hasKeys: async () => false,
        heldHere: async () => false,
        unlock: async () => (log.push("unlock"), { chainId: CHAIN, root: rootFrom(CHAIN, PRF.slice()) }),
        signIn: async () => void log.push("signIn"),
        refuse: (words) => void log.push(`refuse: ${words}`),
        waiting: () => void log.push("waiting"),
        failed: async (words) => void log.push(`failed: ${words}`),
        answerMs: 50,
        ...over,
    };
    return { all, log };
};

const admin = (standing: string, onKeys: (n: number) => object) => {
    let asked = 0;
    return (p: Posted) => {
        if (p.data.ask === "begin") return { from: ADMIN, data: { standing, name: p.data.name } };
        if (p.data.ask === "keys") return { from: ADMIN, data: onKeys(asked++) };
        return undefined;
    };
};

beforeEach(() => vi.useRealTimers());
afterEach(() => vi.unstubAllGlobals());

describe("who may have an account claimed", () => {
    it("speaks to the node's admin page of this network and to no other origin", async () => {
        // (The fault: the channel opened to the invite service's origin, to "*", or to the opener's own.)
        expect(adminOrigin(ROOT, "https:")).toBe(ADMIN);
        const w = world(admin("unclaimed", () => ({ claimed: true })));
        const { all } = steps(w.via);
        expect(await runClaim(all)).toBe("claimed");
        expect(w.posted.length).toBeGreaterThan(1);
        for (const p of w.posted) expect(p.to).toBe(ADMIN);
    });

    it("makes nothing for an opener that answers from another origin", async () => {
        // (The fault: an answer taken from whoever sends it; a passkey made before the opener has answered.)
        for (const from of ["https://evil.example", "https://invite.psibase.example", "https://x-admin.psibase.example.evil.example", "http://x-admin.psibase.example"]) {
            const w = world((p) => ({ from, data: p.data.ask === "begin" ? { standing: "unclaimed", name: p.data.name } : { claimed: true } }));
            const { all, log } = steps(w.via, { answerMs: 30 });
            vi.useFakeTimers();
            const done = runClaim(all);
            await vi.advanceTimersByTimeAsync(25_000);
            expect(await done).toBe("refused");
            vi.useRealTimers();
            expect(log).toEqual([`refuse: ${WORDS.notAdmin}`]);
            // Only the first question was ever posted: no name's keys.
            expect(w.posted.map((p) => p.data.ask)).toEqual(["begin"]);
        }
    });

    it("takes an answer only from the opener's own window", async () => {
        // (The fault: `event.source` not checked: any window on the admin's origin, or a frame of it, answers.)
        const w = world(() => undefined);
        const { all, log } = steps(w.via);
        vi.useFakeTimers();
        const done = runClaim(all);
        await Promise.resolve();
        const n = w.posted[0].data.n;
        w.listeners.forEach((l) => l({ origin: ADMIN, source: { other: true }, data: { [CLAIM_TAG]: 1, n, standing: "unclaimed", name: "danpro" } }));
        await vi.advanceTimersByTimeAsync(25_000);
        expect(await done).toBe("refused");
        expect(log).toEqual([`refuse: ${WORDS.notAdmin}`]);
    });

    it("does nothing with no opener, and nothing in a frame", async () => {
        // (The fault: the frame check missing or made after the opener is spoken to.)
        const none = steps(undefined);
        expect(await runClaim(none.all)).toBe("refused");
        expect(none.log).toEqual([`refuse: ${WORDS.noOpener}`]);
        const w = world(admin("unclaimed", () => ({ claimed: true })));
        const framed = steps(w.via, { framed: true });
        expect(await runClaim(framed.all)).toBe("refused");
        expect(framed.log).toEqual([`refuse: ${WORDS.framed}`]);
        expect(w.posted).toEqual([]);
    });
});

describe("which account is claimed", () => {
    it("refuses a name that is no account, in words, with no passkey made", async () => {
        // (The fault: the opener's word not read, or read after the passkey.)
        const w = world(admin("missing", () => ({ claimed: true })));
        const { all, log } = steps(w.via);
        expect(await runClaim(all)).toBe("refused");
        expect(log).toEqual(["refuse: There is no account @danpro on psibase.example."]);
    });

    it("refuses an account that has its own keys: by the opener's word, and by auth-sig's", async () => {
        // (The fault: only one of the two looked at.)
        const byOpener = world(admin("claimed", () => ({ claimed: true })));
        const a = steps(byOpener.via);
        expect(await runClaim(a.all)).toBe("refused");
        expect(a.log).toEqual(["refuse: @danpro already has its own keys. Sign in with its passkey; a new one is not made for it here."]);

        const byChain = world(admin("unclaimed", () => ({ claimed: true })));
        const b = steps(byChain.via, { hasKeys: async () => true });
        expect(await runClaim(b.all)).toBe("refused");
        expect(b.log).toEqual([`refuse: ${WORDS.claimed("danpro")}`]);
        expect(byChain.posted.map((p) => p.data.ask)).toEqual(["begin", "failed"]);
    });

    it("reads the opener's standing only for the name it was asked about", () => {
        expect(readStanding({ standing: "unclaimed", name: "danpro" }, "danpro")).toBe("unclaimed");
        expect(readStanding({ standing: "unclaimed", name: "other" }, "danpro")).toBeUndefined();
        expect(readStanding({ standing: "yes", name: "danpro" }, "danpro")).toBeUndefined();
        expect(readStanding(undefined, "danpro")).toBeUndefined();
    });
});

describe("what the opener is handed", () => {
    it("is the name and the two public keys a sign-up derives for that name on that chain", async () => {
        // (The fault: other sequence numbers, the keys of another name or chain, owner and active exchanged.)
        const want = expected(CHAIN, PRF, "danpro");
        expect(claimKeys({ chainId: CHAIN, root: rootFrom(CHAIN, PRF.slice()) }, "danpro")).toEqual(want.keys);
        const w = world(admin("unclaimed", () => ({ claimed: true })));
        const { all } = steps(w.via);
        await runClaim(all);
        const handed = w.posted.find((p) => p.data.ask === "keys")!.data;
        expect(handed.name).toBe("danpro");
        expect(handed.owner).toEqual(want.keys.owner);
        expect(handed.active).toEqual(want.keys.active);
        // Another chain's id, another name: other keys
        expect(claimKeys({ chainId: new Uint8Array(32).fill(0x5d), root: rootFrom(new Uint8Array(32).fill(0x5d), PRF.slice()) }, "danpro")).toEqual(expected(new Uint8Array(32).fill(0x5d), PRF, "danpro").keys);
        expect(claimKeys({ chainId: CHAIN, root: rootFrom(CHAIN, PRF.slice()) }, "danpra")).toEqual(expected(CHAIN, PRF, "danpra").keys);
        expect(want.keys.owner.key).not.toBe(want.keys.active.key);
    });

    it("has nothing private in it", async () => {
        // (The fault: the unlocked value, a secret or the passkey's answer spread into the message.)
        const want = expected(CHAIN, PRF, "danpro");
        const w = world(admin("unclaimed", () => ({ claimed: true })));
        const { all } = steps(w.via);
        await runClaim(all);
        for (const p of w.posted) {
            const allowed = p.data.ask === "keys" ? ["active", "ask", "claim", "n", "name", "owner"] : p.data.ask === "begin" ? ["ask", "claim", "n", "name"] : ["ask", "claim", "code", "n"];
            for (const member of Object.keys(p.data)) expect(allowed).toContain(member);
            const text = JSON.stringify(p.data, (_, v) => (v instanceof Uint8Array ? bytesToHex(v) : v));
            for (const secret of [want.root, want.owner, want.active, PRF]) expect(text).not.toContain(bytesToHex(secret));
        }
        const handed = w.posted.find((p) => p.data.ask === "keys")!.data as { owner: object; active: object };
        expect(Object.keys(handed.owner).sort()).toEqual(["key", "seq"]);
        expect(Object.keys(handed.active).sort()).toEqual(["key", "seq"]);
    });
});

describe("how it ends", () => {
    it("signs the account in only once the opener says claimed", async () => {
        // (The fault: the sign-in made when the keys are handed over, or after a failure.)
        const w = world(admin("unclaimed", () => ({ claimed: true })));
        const { all, log } = steps(w.via);
        expect(await runClaim(all)).toBe("claimed");
        expect(log).toEqual(["unlock", "waiting", "signIn"]);
    });

    it("says a failure in the opener's words and tries again with the same passkey and the same keys", async () => {
        // (The fault: a second passkey made for the name on Try again; other keys handed over the second time.)
        const w = world(admin("unclaimed", (n) => (n === 0 ? { claimed: false, words: "The node's vault is locked." } : { claimed: true })));
        const { all, log } = steps(w.via);
        expect(await runClaim(all)).toBe("claimed");
        expect(log).toEqual(["unlock", "waiting", "failed: The node's vault is locked.", "waiting", "signIn"]);
        const [first, second] = w.posted.filter((p) => p.data.ask === "keys").map((p) => p.data);
        expect(second.owner).toEqual(first.owner);
        expect(second.active).toEqual(first.active);
        expect(second.n).not.toBe(first.n);
    });

    it("treats no answer as a failure, not as claimed", async () => {
        const w = world((p) => (p.data.ask === "begin" ? { from: ADMIN, data: { standing: "unclaimed", name: p.data.name } } : undefined));
        let tries = 0;
        const { all, log } = steps(w.via, {
            answerMs: 10,
            failed: async (words) => {
                log.push(`failed: ${words}`);
                if (++tries === 2) throw new Error("stop");
            },
        });
        await expect(runClaim(all)).rejects.toThrow("stop");
        expect(log).toEqual(["unlock", "waiting", `failed: ${NO_ANSWER}`, "waiting", `failed: ${NO_ANSWER}`]);
    });

    it("reads the opener's words as text", () => {
        expect(readClaimOutcome({ claimed: true })).toEqual({ claimed: true });
        expect(readClaimOutcome({ claimed: "yes", words: "no\n  good" })).toEqual({ claimed: false, words: "no good" });
        expect(readClaimOutcome({ claimed: false })).toEqual({ claimed: false, words: "The node's admin page did not say why." });
    });
});
