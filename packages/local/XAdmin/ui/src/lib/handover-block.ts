// THE BLOCK THE SIGN-IN PAGE HANDS BACK for "this passkey's keys for <account>" (lib/handover-return.ts), and what
// this page makes of it. The shape is said HERE and nowhere else on this page:
//
//   {"account":"X","owner":{"key":"<hex>","seq":"0"},"active":{"key":"<hex>","seq":"0"},"proof":{"owner":"<hex>","active":"<hex>"}}
//
// `key`: lowercase hex of a DER SubjectPublicKeyInfo, secp256k1 with a compressed point. `seq`: "0". `proof`: each
// key's signature that somebody holds it, 128 lowercase hex digits, which the node checks. Nothing in it is a
// secret. Inside this page a key is its bytes; hex is what travels and what is shown.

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
    const { key, seq } = said as { key?: unknown; seq?: unknown };
    if (typeof key !== "string" || !/^([0-9a-f]{2})+$/.test(key)) throw new Error(`the ${which} key is not lowercase hex`);
    if (seq !== "0") throw new Error(`the ${which} key is not a passkey's first key`);
    const der = fromHex(key);
    if (curveOf(der) !== "secp256k1" || der.length !== 56) throw new Error(`the ${which} key is not a key a hand-over takes`);
    return { key: der, seq: 0n };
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
 * The block is whole, and its owner key and its active key are ONE key: an account needs two (the node refuses the
 * same, x-admin: "The owner key and the active key are one key: an account needs two."). Told apart from a block
 * that is not one, because what the person is then told is another thing (lib/handover-return.ts, `SAME_KEY_TWICE`).
 */
export class OneKeyTwice extends Error {
    constructor() {
        super("one key twice");
    }
}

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
    if ((said as { account: unknown }).account !== account) throw new Error("keys for another account");
    const block: HandoverBlock = { account, owner: keyOf("owner", owner), active: keyOf("active", active) };
    if (block.owner.key.every((b, i) => b === block.active.key[i])) throw new OneKeyTwice();
    return { ...block, proof: { owner: signed.owner, active: signed.active } };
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
