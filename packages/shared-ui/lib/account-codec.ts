// AccountNumber wire codec shared by the host, key derivation and browser apps.
// The complete u64 must never pass through Number. Arithmetic coder intermediates
// are exact in JS: the range is at most 2^32 and each model total at most 2^15.
import { accountModel } from "./account-model.ts";

import { isAccountName, MAX_ACCOUNT_NAME_LENGTH, MAX_SUBACCOUNT } from "./account-form.ts";
export { isAccountName, MAX_ACCOUNT_NAME_LENGTH, MAX_SUBACCOUNT };

const alphabet = "\0eaorintsldhmcuygbpkw-f12v0j3z9x47856q";
const quarter = 0x40000000;
const half = 0x80000000;
const tag = 1n << 63n;
const mask = (1n << 55n) - 1n;

// Each row holds 38 four-bit exponents and a little-endian total. Row and
// symbol zero mean start and end of name, respectively.
const weight = (row: number, i: number) => 1 << ((accountModel[row + (i >> 1)] >> (4 * (i & 1))) & 15);
const total = (row: number) => accountModel[row + 19] + 256 * accountModel[row + 20];

function compress(name: string): bigint | undefined {
    let row = 0, low = 0, high = 0xffffffff;
    let bits = 0n, used = 0, pending = 0;
    const emit = (bit: bigint) => {
        bits = (bits << 1n) | bit;
        while (pending > 0) {
            bits = (bits << 1n) | (1n - bit);
            --pending;
        }
    };
    for (let pos = 0; pos <= name.length; ++pos) {
        const symbol = pos === name.length ? 0 : alphabet.indexOf(name[pos]);
        let start = 0;
        for (let i = 0; i < symbol; ++i) start += weight(row, i);
        const range = high - low + 1;
        high = low + Math.floor(range * (start + weight(row, symbol)) / total(row)) - 1;
        low += Math.floor(range * start / total(row));
        row = symbol * 21;
        for (;;) {
            if (high < half) emit(0n);
            else if (low >= half) emit(1n);
            else if (low >= quarter && high < 3 * quarter) {
                ++pending;
                low -= quarter;
                high -= quarter;
            } else break;
            // Every normalization emits one bit, possibly deferred. Reserve
            // two more for termination, even if they would both be zero.
            if (++used > 53) return undefined;
            low = (low * 2) >>> 0;
            high = (high * 2 + 1) >>> 0;
        }
    }
    ++pending;
    emit(low < quarter ? 0n : 1n);
    return bits << BigInt(53 - used);
}

function decompress(payload: bigint): string {
    let row = 0, low = 0, high = 0xffffffff;
    let value = Number(payload >> 23n);
    const tail = Number(payload & 0x7fffffn);
    let remaining = 23;
    let name = "";
    while (name.length <= MAX_ACCOUNT_NAME_LENGTH) {
        const range = high - low + 1;
        const scaled = Math.floor(((value - low + 1) * total(row) - 1) / range);
        let symbol = 0, start = 0;
        while (start + weight(row, symbol) <= scaled) start += weight(row, symbol++);
        // Reject non-canonical encodings including nonzero bits after termination.
        if (!symbol) return isAccountName(name) && compress(name) === payload ? name : "";
        name += alphabet[symbol];
        high = low + Math.floor(range * (start + weight(row, symbol)) / total(row)) - 1;
        low += Math.floor(range * start / total(row));
        row = symbol * 21;
        for (;;) {
            if (high >= half && low < half) {
                if (low < quarter || high >= 3 * quarter) break;
                value -= quarter;
                low -= quarter;
                high -= quarter;
            }
            const bit = remaining ? (tail >> --remaining) & 1 : 0;
            value = (value * 2 + bit) >>> 0;
            low = (low * 2) >>> 0;
            high = (high * 2 + 1) >>> 0;
        }
    }
    return "";
}

// XXH64 (xxHash, 64 bits) with seed 0, of the canonical spelling: the hash of a name whose arithmetic code does
// not fit. PSIO's method codec uses the same function. Names are ASCII.
export function xxh64(name: string): bigint {
    const u = (n: bigint) => BigInt.asUintN(64, n);
    const rotl = (n: bigint, by: bigint) => u((n << by) | (n >> (64n - by)));
    const P1 = 0x9e3779b185ebca87n, P2 = 0xc2b2ae3d27d4eb4fn, P3 = 0x165667b19e3779f9n, P4 = 0x85ebca77c2b2ae63n, P5 = 0x27d4eb2f165667c5n;
    const read = (at: number, n: number) => {
        let word = 0n;
        for (let j = n; j > 0; --j) word = (word << 8n) | BigInt(name.charCodeAt(at + j - 1) & 255);
        return word;
    };
    const round = (acc: bigint, input: bigint) => u(rotl(u(acc + input * P2), 31n) * P1);
    const merge = (acc: bigint, lane: bigint) => u((acc ^ round(0n, lane)) * P1 + P4);
    const n = name.length;
    let i = 0;
    let h = P5;
    if (n >= 32) {
        let v1 = u(P1 + P2), v2 = P2, v3 = 0n, v4 = u(-P1);
        for (; i + 32 <= n; i += 32) {
            v1 = round(v1, read(i, 8));
            v2 = round(v2, read(i + 8, 8));
            v3 = round(v3, read(i + 16, 8));
            v4 = round(v4, read(i + 24, 8));
        }
        h = u(rotl(v1, 1n) + rotl(v2, 7n) + rotl(v3, 12n) + rotl(v4, 18n));
        h = merge(merge(merge(merge(h, v1), v2), v3), v4);
    }
    h = u(h + BigInt(n));
    for (; i + 8 <= n; i += 8) {
        h ^= round(0n, read(i, 8));
        h = u(rotl(h, 27n) * P1 + P4);
    }
    if (i + 4 <= n) {
        h ^= u(read(i, 4) * P1);
        h = u(rotl(h, 23n) * P2 + P3);
        i += 4;
    }
    for (; i < n; ++i) {
        h ^= u(BigInt(name.charCodeAt(i) & 255) * P5);
        h = u(rotl(h, 11n) * P1);
    }
    h ^= h >> 33n;
    h = u(h * P2);
    h ^= h >> 29n;
    h = u(h * P3);
    return h ^ (h >> 32n);
}

/** A literal base name for user input and key derivation. Zero means invalid. */
export function accountNumber(name: string): bigint {
    if (!isAccountName(name)) return 0n;
    const payload = compress(name);
    return payload === undefined ? tag | ((xxh64(name) & mask) << 8n) : payload << 8n;
}

// The text of an ID with no spelling: "#" and 13 characters of lower-case RFC 4648 base32, the number
// big-endian, the first character its top 4 bits. PSIO writes a method number with no readable name the same way.
const BASE32 = "abcdefghijklmnopqrstuvwxyz234567";
function toBase32(id: bigint): string {
    let text = "#" + BASE32[Number(id >> 60n)];
    for (let shift = 55n; shift >= 0n; shift -= 5n) text += BASE32[Number((id >> shift) & 31n)];
    return text;
}
function fromBase32(text: string): bigint {
    let id = 0n;
    for (const c of text.slice(1)) id = (id << 5n) | BigInt(BASE32.indexOf(c));
    return id;
}

/** Wire/debug syntax also permits a subaccount and an opaque tagged ID. */
export function accountNumberFromString(text: string): bigint {
    if (text.length > MAX_ACCOUNT_NAME_LENGTH + 4) return 0n;
    const sep = text.indexOf("+");
    const base = sep === -1 ? text : text.slice(0, sep);
    // An ID has one text form: the # form of a primary that has a spelling
    // is refused. The null primary has none, so its subaccounts are in that form.
    const literal = /^#[a-p][a-z2-7]{10}[aiqy]a$/.test(base);
    const id = literal ? fromBase32(base) : accountNumber(base);
    if (literal && !(id & tag) && decompress(id >> 8n)) return 0n;
    if (sep === -1) return id;
    if (!id && !literal) return 0n;
    const sub = text.slice(sep + 1);
    return /^[1-9][0-9]{0,2}$/.test(sub) && Number(sub) <= MAX_SUBACCOUNT ? id | BigInt(sub) : 0n;
}

/** Context-free text. Resolve tagged IDs through Accounts before displaying a user name. */
export function accountName(id: bigint): string {
    if (id <= 0n || id >= 1n << 64n) return "";
    const base = id & ~255n;
    // A primary with a clear tag that is no spelling's code is written with #
    // too: only the null account is the empty string.
    const name = (base & tag ? "" : decompress(base >> 8n)) || toBase32(base);
    const sub = id & 255n;
    return sub ? name + "+" + sub : name;
}
