// THE BLOCK A PERSON PASTES TO TAKE THE PRODUCER'S ACCOUNT: what the
// sign-in page gives them for "this passkey's keys for <account>", one line
// of text, and what this page makes of it. The shape is said HERE and
// nowhere else:
//
//   {"account":"X","owner":{"key":"<hex>","seq":"0"},"active":{"key":"<hex>","seq":"0"}}
//
// `key`: lowercase hex of a DER SubjectPublicKeyInfo, P-256 or secp256k1.
// `seq`: a string of decimal digits (what the key was derived with).
// Nothing in it is a secret. Inside this page a key is its bytes; hex is
// what is pasted and what is shown.

export interface HandoverKey {
    /** The DER SubjectPublicKeyInfo. */
    key: Uint8Array;
    seq: bigint;
}

export interface HandoverBlock {
    account: string;
    owner: HandoverKey;
    active: HandoverKey;
}

const EC_PUBLIC_KEY = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const CURVES: { name: string; oid: number[] }[] = [
    { name: "P-256", oid: [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07] },
    { name: "secp256k1", oid: [0x2b, 0x81, 0x04, 0x00, 0x0a] },
];

/**
 * The curve of a DER SubjectPublicKeyInfo of an elliptic-curve key, with
 * its point compressed (33 bytes) or not (65): "P-256", "secp256k1", or
 * nothing for anything else.
 */
export const curveOf = (der: Uint8Array): string | undefined => {
    for (const curve of CURVES) {
        for (const point of [33, 65]) {
            const algorithm = [0x30, 2 + EC_PUBLIC_KEY.length + 2 + curve.oid.length, 0x06, EC_PUBLIC_KEY.length, ...EC_PUBLIC_KEY, 0x06, curve.oid.length, ...curve.oid];
            const head = [0x30, algorithm.length + 3 + point, ...algorithm, 0x03, point + 1, 0x00];
            if (der.length !== head.length + point || !head.every((b, i) => der[i] === b)) continue;
            const first = der[head.length];
            if (point === 33 ? first === 2 || first === 3 : first === 4) return curve.name;
        }
    }
    return undefined;
};

const fromHex = (hex: string): Uint8Array => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));

const keyOf = (which: string, said: unknown): HandoverKey => {
    if (typeof said !== "object" || said === null) throw new Error(`The pasted text has no ${which} key.`);
    const { key, seq } = said as { key?: unknown; seq?: unknown };
    if (typeof key !== "string" || !/^([0-9a-f]{2})+$/.test(key))
        throw new Error(`The ${which} key is not written as lowercase hex.`);
    if (typeof seq !== "string" || !/^[0-9]{1,19}$/.test(seq))
        throw new Error(`The ${which} key's number ("seq") is not a string of digits.`);
    const der = fromHex(key);
    if (!curveOf(der)) throw new Error(`The ${which} key is not a P-256 or secp256k1 public key.`);
    return { key: der, seq: BigInt(seq) };
};

/** The members of `said`, exactly `names` and no other. */
const only = (said: unknown, names: string[]): boolean =>
    typeof said === "object" && said !== null && !Array.isArray(said) && Object.keys(said).sort().join() === [...names].sort().join();

/** The block a return carries: the keys, and each key's proof that somebody holds it (128 lowercase hex digits). */
export interface ReturnedBlock extends HandoverBlock {
    proof: { owner: string; active: string };
}

const PROOF = /^[0-9a-f]{128}$/;

/**
 * THE BLOCK AS A RETURN FROM THE SIGN-IN PAGE CARRIES IT (lib/handover-return.ts), read STRICTLY: nobody compares
 * short ids before these keys are set, so nothing but the one shape is taken. Exactly
 * `{account, owner, active, proof}`, each key exactly `{key, seq}` with `seq` "0", the proof exactly
 * `{owner, active}`, each a signature as 128 lowercase hex digits; the account is the one that was asked for; both
 * keys are secp256k1 public keys in DER with a compressed point (what the network's Vault makes for an account),
 * and they are two keys. Anything else throws. WHETHER THE PROOF HOLDS IS THE NODE'S TO SAY (x-admin,
 * src/HandoverProof.hpp), not this page's: the page passes the block on as it came.
 */
export const parseReturnedBlock = (text: string, account: string): ReturnedBlock => {
    let said: unknown;
    try {
        said = JSON.parse(text);
    } catch {
        throw new Error("not the block");
    }
    if (!only(said, ["account", "owner", "active", "proof"])) throw new Error("not the block's members");
    const { owner, active, proof } = said as { owner: unknown; active: unknown; proof: unknown };
    if (!only(owner, ["key", "seq"]) || !only(active, ["key", "seq"])) throw new Error("not a key's members");
    if (!only(proof, ["owner", "active"])) throw new Error("not a proof's members");
    const signed = proof as { owner: unknown; active: unknown };
    if (typeof signed.owner !== "string" || typeof signed.active !== "string" || !PROOF.test(signed.owner) || !PROOF.test(signed.active))
        throw new Error("not a proof");
    const block = parseHandoverBlock(text, account);
    for (const key of [block.owner, block.active]) {
        if (key.seq !== 0n) throw new Error("not a passkey's first key");
        if (curveOf(key.key) !== "secp256k1" || key.key.length !== 56) throw new Error("not a key a hand-over takes");
    }
    if (block.owner.key.every((b, i) => b === block.active.key[i])) throw new Error("one key twice");
    return { ...block, proof: { owner: signed.owner, active: signed.active } };
};

/**
 * The pasted text as a block, for the producer's account `producer` of
 * this node. Refuses, in words, text that is not the one shape, and a
 * block for another account.
 */
export const parseHandoverBlock = (text: string, producer: string): HandoverBlock => {
    let said: unknown;
    try {
        said = JSON.parse(text.trim());
    } catch {
        throw new Error("This is not the text the sign-in page gives: copy the whole block again.");
    }
    if (typeof said !== "object" || said === null || Array.isArray(said))
        throw new Error("This is not the text the sign-in page gives: copy the whole block again.");
    const { account, owner, active } = said as { account?: unknown; owner?: unknown; active?: unknown };
    if (typeof account !== "string" || account === "") throw new Error("The pasted text names no account.");
    if (account !== producer)
        throw new Error(`These keys are for the account ${account}. This node's producer account is ${producer}: on the sign-in page, ask for the keys for ${producer}.`);
    return { account, owner: keyOf("owner", owner), active: keyOf("active", active) };
};

/**
 * A KEY'S SHORT ID, to compare by eye with the one the sign-in page shows:
 * the first 8 hex characters of SHA-256 over the key's DER bytes, written
 * as two groups of four ("3fa9 c21e").
 */
export const shortId = async (der: Uint8Array): Promise<string> => {
    const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", der as BufferSource));
    const hex = [...digest.slice(0, 4)].map((b) => b.toString(16).padStart(2, "0")).join("");
    return `${hex.slice(0, 4)} ${hex.slice(4)}`;
};
