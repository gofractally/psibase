// THE ASK: how one account learns, from the other account's own vault, the key that vault makes for an app
// (packages/user/KeyRoots/APP-KEYS-DESIGN.md, section 6C). The same three operations as `psibase_app_keys`'
// `ask.rs`, byte for byte (the vectors of `rust/psibase_app_keys/tests/ask_key.rs` are this file's test):
//
//   ask         the asker's vault: `nonce[16] || eph[33]`, to put beside a message;
//   answer      the asked account's vault: `nonce[16] || box`, to put beside the person's own reply;
//   open        the asker's vault: the kind and the key the answer holds.
//
// Only the holder of the asked account's first-contact private key can answer: the box is under a secret agreed
// with THE ASK KEY, a child of the published first-contact key at a path of four steps (an app's child is at
// three). Nothing is signed; the asker could have made the answer, so it proves nothing to a third party. What is
// answered is a PUBLIC key. The asker keeps nothing between the two: its one-time secret is made again from its own
// extension in `key-roots` and the ask's random bytes, which come back with the answer.
//
// Nothing in this module stores anything or talks to anyone.
import { concatBytes, utf8ToBytes } from "@noble/hashes/utils";

import { type Whose, appSecret, extendedPrivate, extensionOf, firstContactPrivate, plainPrivate, publicKeyOf } from "./app-keys";
import { type AppScope, appNumber, KeyRootError, type Xprv, type Xpub, boxOpen, boxSeal, ckdPriv, ckdPub, decapsulate, decodeXpub, encapsulate, encodeXpub, publicOf } from "./key-roots";

/** "ask", then three zeros. */
export const ASK_PATH = [0x0061736b, 0, 0, 0] as const;
export const ASK_DOMAIN = "psibase/key-ask/v1";
/** The account number of `key-roots`: the app in the scope of every ask. */
export const KEY_ROOTS = appNumber("key-roots");
export const ASK_NONCE = 16;
export const ASK_LEN = ASK_NONCE + 33;
/** The kinds of key an answer holds: what a row would hold. */
export type AnswerKind = 1 | 2;

const u64le = (v: bigint) => {
    const out = new Uint8Array(8);
    new DataView(out.buffer).setBigUint64(0, v, true);
    return out;
};
const bad = (why: string) => new KeyRootError("invalid-input", why);

/** THE ASK KEY of an account, by anybody, from its `Account` row. */
export const askKey = (firstContact: Xpub): Uint8Array => ASK_PATH.reduce(ckdPub, firstContact).key;

/** Its private half: FOR THE ACCOUNT'S VAULT ALONE, to use and wipe. With the row it gives the first-contact root. */
const askPrivate = (firstContact: Xprv): Uint8Array => {
    let node = firstContact;
    for (const index of ASK_PATH) {
        const next = ckdPriv(node, index);
        if (node !== firstContact) {
            node.key.fill(0);
            node.chainCode.fill(0);
        }
        node = next;
    }
    node.chainCode.fill(0);
    return node.key;
};

/** What an answer's secret and box are bound to: the app, the ask's own bytes, and THE KIND of key answered (so that one secret never seals two texts). */
const contextOf = (app: bigint, nonce: Uint8Array, kind: number) => concatBytes(utf8ToBytes(ASK_DOMAIN), u64le(app), nonce, Uint8Array.of(kind));

/** The asker's one-time secret of ONE ask. `e`: the asker's extension in `key-roots`. Never stored. */
const oneTime = (e: Uint8Array, asker: Whose, asked: bigint, app: bigint, nonce: Uint8Array) => {
    if (asked === 0n || app === 0n || nonce.length !== ASK_NONCE) throw bad("an ask names an account, an app and 16 random bytes");
    return appSecret(e, { chainId: asker.chainId, account: asker.account, app: KEY_ROOTS }, concatBytes(utf8ToBytes(ASK_DOMAIN), u64le(asked), u64le(app), nonce));
};
const scopeOf = (chainId: Uint8Array, asked: bigint): AppScope => ({ chainId, account: asked, app: KEY_ROOTS });

/** THE ASKER'S VAULT, first. `m`: the asker's master. `firstContact`: the asked account's row, 65 bytes, as the host read it. Answers 49 bytes, all public. */
export const ask = (m: Uint8Array, asker: Whose, asked: bigint, firstContact: Uint8Array, app: bigint, nonce: Uint8Array): Uint8Array => {
    // (The row is checked to be one, so that no ask is made to a key nobody can answer under.)
    askKey(decodeXpub(firstContact));
    const ext = extensionOf(m, asker, KEY_ROOTS);
    let e: Uint8Array | undefined;
    try {
        e = oneTime(ext, asker, asked, app, nonce);
        return concatBytes(nonce, publicKeyOf(e));
    } finally {
        ext.fill(0);
        e?.fill(0);
    }
};

/**
 * THE ASKED ACCOUNT'S VAULT. `m`: its master. `kind` and the key are THE VAULT'S OWN derived values, the app's key
 * under the label `enc`: no caller's bytes are sealed. Answers `nonce || box`: 66 bytes for a plain key, 98 for an
 * extended one.
 */
export const answer = async (m: Uint8Array, whose: Whose, app: bigint, kind: AnswerKind, asked: Uint8Array): Promise<Uint8Array> => {
    if (!(asked instanceof Uint8Array) || asked.length !== ASK_LEN || app === 0n) throw bad("an ask is 49 bytes, about an app");
    if (kind !== 1 && kind !== 2) throw bad("a key is plain (1) or extended (2)");
    const nonce = asked.slice(0, ASK_NONCE);
    const eph = asked.slice(ASK_NONCE);
    const ext = extensionOf(m, whose, app);
    let key: Uint8Array;
    try {
        if (kind === 1) {
            const d = plainPrivate(ext, whose, app, "enc");
            try {
                key = publicKeyOf(d);
            } finally {
                d.fill(0);
            }
        } else {
            const x = extendedPrivate(ext, whose, app, "enc");
            try {
                key = encodeXpub(publicOf(x));
            } finally {
                x.key.fill(0);
                x.chainCode.fill(0);
            }
        }
    } finally {
        ext.fill(0);
    }
    const about = contextOf(app, nonce, kind);
    const first = firstContactPrivate(m, whose);
    let d: Uint8Array | undefined;
    let secret: Uint8Array;
    try {
        d = askPrivate(first);
        secret = decapsulate(d, scopeOf(whose.chainId, whose.account), about, eph);
    } finally {
        first.key.fill(0);
        first.chainCode.fill(0);
        d?.fill(0);
    }
    try {
        return concatBytes(nonce, await boxSeal(secret, about, concatBytes(Uint8Array.of(kind), key)));
    } finally {
        secret.fill(0);
    }
};

/** The secret an answer of `kind` to this ask is under, by the asker: made, and wiped by the caller. Undefined: the answer is of no kind's length. */
export const answerSecret = (m: Uint8Array, asker: Whose, asked: bigint, firstContact: Uint8Array, app: bigint, answered: Uint8Array): { secret: Uint8Array; about: Uint8Array; kind: AnswerKind } | undefined => {
    if (!(answered instanceof Uint8Array)) throw bad("an answer is bytes");
    const kind = answered.length - ASK_NONCE === 50 ? 1 : answered.length - ASK_NONCE === 82 ? 2 : undefined;
    if (!kind) return undefined;
    const to = askKey(decodeXpub(firstContact));
    const nonce = answered.slice(0, ASK_NONCE);
    const about = contextOf(app, nonce, kind);
    const ext = extensionOf(m, asker, KEY_ROOTS);
    let e: Uint8Array | undefined;
    try {
        e = oneTime(ext, asker, asked, app, nonce);
        return { secret: encapsulate(to, scopeOf(asker.chainId, asked), about, e).secret, about, kind };
    } finally {
        ext.fill(0);
        e?.fill(0);
    }
};

/**
 * THE ASKER'S VAULT, second: what an answer says. Undefined where it is not the answer of `asked`'s vault to an ask
 * of THIS account about THIS app (another ask, another app, another account's row, changed bytes). Both values are
 * public. `under`: `answerSecret`'s, which this wipes.
 */
export const openAnswer = async (under: { secret: Uint8Array; about: Uint8Array; kind: AnswerKind } | undefined, answered: Uint8Array): Promise<{ kind: AnswerKind; key: Uint8Array } | undefined> => {
    if (!under) return undefined;
    try {
        const said = await boxOpen(under.secret, under.about, answered.slice(ASK_NONCE)).catch(() => undefined);
        if (!said || said[0] !== under.kind) return undefined;
        const key = said.slice(1);
        if (under.kind === 1) publicKeyCheck(key);
        else decodeXpub(key);
        return { kind: under.kind, key };
    } catch {
        return undefined;
    } finally {
        under.secret.fill(0);
    }
};
const publicKeyCheck = (key: Uint8Array) => {
    // (A compressed point of the curve: an extended key of it with any chain code decodes exactly when it is one.)
    decodeXpub(concatBytes(key, new Uint8Array(32)));
};
