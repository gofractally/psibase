import { accountNamePattern, appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
// A GRANT: what the vault's own page places in one app's partition so that
// the vault's frame there can work (gofractally/psibase#2334, "keys in each
// app's partition", section 1). It is for one account in one app, and holds
// what makes that app's keys and nobody else's: V is not in it.
//
// THE ENCODING IS VERSIONED AND CLOSED. The first byte is the version. A
// version's fields are exactly the ones below, in this order, and the bytes
// end where the last field ends: anything after it, a field cut short, or a
// version this code does not know is an error, never something skipped.
// Adding a field means a new version number and a decoder for it.
//
//   version 1
//     u8        1
//     [32]      chain id
//     name      account            (u8 length, then that many bytes; 1 to 24)
//     name      app
//     u32le     epoch              (the account's, when the grant was made)
//     u64le     time               (seconds since 1970, when it was made)
//     [32]      partition secret   (the vault's page keeps it too: a later
//                                   request from this frame to the page is
//                                   told from a forged one by it)
//     u8        curve of the signing key: 1 = secp256k1, 2 = P-256
//     [32]      the account's signing (active) key
//     [32]      V_S: the app's own secret (derive.ts `serviceSecret`)
//     [32]      the settings key of the account in the app
//     u16le     n, then n phrases brought in:      name8, u16le length, text
//     u16le     n, then n erasable sub-seeds:      name8, [32]
//
//   (A key per account with no service in it, the same in every app's
//   partition and handed only to Supervisor's own code, is under
//   discussion: a HOST KEY, K(V, 5). It is not made and not here. Its place
//   would be after the settings key, as version 2.)
//
// `name8` is a sub-seed's name in the app's own space: u8 length, 1 to 32
// bytes.

export const GRANT_VERSION = 1;
/** The most a grant may be as text once sealed (base64url): what an address fragment is trusted to carry. */
export const MAX_SEALED_TEXT = 16 * 1024;

export interface Grant {
    chainId: Uint8Array;
    account: string;
    app: string;
    epoch: number;
    /** Seconds since 1970. */
    time: number;
    partitionSecret: Uint8Array;
    signingKey: { curve: "k1" | "r1"; secret: Uint8Array };
    serviceSecret: Uint8Array;
    settingsKey: Uint8Array;
    /** Phrases brought in, by their name in the app's space. */
    imported: Record<string, string>;
    /** The kept bytes of the app's erasable sub-seeds, by name. */
    erasable: Record<string, Uint8Array>;
}

const namePattern = (what: string) => what === "app" ? appNamePattern : accountNamePattern;
const utf8 = new TextEncoder();
const text = new TextDecoder("utf-8", { fatal: true });

const need32 = (b: Uint8Array, what: string) => {
    if (!(b instanceof Uint8Array) || b.length !== 32) throw new Error(`a grant's ${what} is 32 bytes`);
    return b;
};

export const encodeGrant = (g: Grant): Uint8Array => {
    const parts: Uint8Array[] = [];
    const u8 = (v: number) => parts.push(Uint8Array.of(v));
    const u16 = (v: number) => parts.push(Uint8Array.of(v & 0xff, v >>> 8));
    const name = (n: string, what: string) => {
        if (!namePattern(what).test(n)) throw new Error(`a grant's ${what} is an account name`);
        const b = utf8.encode(n);
        u8(b.length);
        parts.push(b);
    };
    const name8 = (n: string) => {
        const b = utf8.encode(n);
        if (b.length < 1 || b.length > 32) throw new Error("a sub-seed's name is 1 to 32 bytes");
        u8(b.length);
        parts.push(b);
    };
    u8(GRANT_VERSION);
    parts.push(need32(g.chainId, "chain id"));
    name(g.account, "account");
    name(g.app, "app");
    if (!Number.isInteger(g.epoch) || g.epoch < 0 || g.epoch > 0xffffffff) throw new Error("a grant's epoch is a 32-bit number");
    const epoch = new Uint8Array(4);
    new DataView(epoch.buffer).setUint32(0, g.epoch, true);
    parts.push(epoch);
    if (!Number.isInteger(g.time) || g.time < 0) throw new Error("a grant's time is a whole number of seconds");
    const time = new Uint8Array(8);
    new DataView(time.buffer).setBigUint64(0, BigInt(g.time), true);
    parts.push(time);
    parts.push(need32(g.partitionSecret, "partition secret"));
    u8(g.signingKey.curve === "k1" ? 1 : 2);
    parts.push(need32(g.signingKey.secret, "signing key"));
    parts.push(need32(g.serviceSecret, "service secret"));
    parts.push(need32(g.settingsKey, "settings key"));
    const phrases = Object.keys(g.imported).sort();
    if (phrases.length > 0xffff) throw new Error("too many phrases");
    u16(phrases.length);
    for (const n of phrases) {
        name8(n);
        const b = utf8.encode(g.imported[n]);
        if (b.length > 0xffff) throw new Error("a phrase is too long");
        u16(b.length);
        parts.push(b);
    }
    const erasable = Object.keys(g.erasable).sort();
    if (erasable.length > 0xffff) throw new Error("too many sub-seeds");
    u16(erasable.length);
    for (const n of erasable) {
        name8(n);
        parts.push(need32(g.erasable[n], "erasable sub-seed"));
    }
    const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
    let at = 0;
    for (const p of parts) {
        out.set(p, at);
        at += p.length;
    }
    return out;
};

export const decodeGrant = (bytes: Uint8Array): Grant => {
    let at = 0;
    const take = (n: number) => {
        if (at + n > bytes.length) throw new Error("a grant that is cut short");
        const out = bytes.slice(at, at + n);
        at += n;
        return out;
    };
    const u8 = () => take(1)[0];
    const u16 = () => {
        const b = take(2);
        return b[0] | (b[1] << 8);
    };
    const name = (what: string) => {
        const n = text.decode(take(u8()));
        if (!namePattern(what).test(n)) throw new Error(`a grant's ${what} is not an account name`);
        return n;
    };
    const name8 = () => {
        const length = u8();
        if (length < 1 || length > 32) throw new Error("a sub-seed's name is 1 to 32 bytes");
        return text.decode(take(length));
    };
    const version = u8();
    if (version !== GRANT_VERSION) throw new Error(`a grant of version ${version}, which this vault does not read`);
    const chainId = take(32);
    const account = name("account");
    const app = name("app");
    const epoch = new DataView(take(4).buffer).getUint32(0, true);
    const seconds = new DataView(take(8).buffer).getBigUint64(0, true);
    if (seconds > BigInt(Number.MAX_SAFE_INTEGER)) throw new Error("a grant's time is not a time");
    const partitionSecret = take(32);
    const curveByte = u8();
    if (curveByte !== 1 && curveByte !== 2) throw new Error("a grant's signing key is of a curve this vault does not know");
    const secret = take(32);
    const serviceSecret = take(32);
    const settingsKey = take(32);
    const imported: Record<string, string> = {};
    for (let n = u16(); n > 0; --n) {
        const key = name8();
        if (key in imported) throw new Error("a grant names a phrase twice");
        imported[key] = text.decode(take(u16()));
    }
    const erasable: Record<string, Uint8Array> = {};
    for (let n = u16(); n > 0; --n) {
        const key = name8();
        if (key in erasable) throw new Error("a grant names a sub-seed twice");
        erasable[key] = take(32);
    }
    if (at !== bytes.length) throw new Error("a grant with more in it than its version has");
    return {
        chainId,
        account,
        app,
        epoch,
        time: Number(seconds),
        partitionSecret,
        signingKey: { curve: curveByte === 1 ? "k1" : "r1", secret },
        serviceSecret,
        settingsKey,
        imported,
        erasable,
    };
};
