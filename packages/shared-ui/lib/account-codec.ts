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

// Raw SeaHash as in PSIO. Names are ASCII and occupy at most three words.
function seaHash(name: string): bigint {
    const p = 0x6eed0e9da4d94a4fn;
    const diffuse = (n: bigint) => {
        const v = BigInt.asUintN(64, n * p);
        return BigInt.asUintN(64, (v ^ ((v >> 32n) >> (v >> 60n))) * p);
    };
    const state = [0x16f11fe89b0d677cn, 0xb480a793d8e6c86cn, 0x6fe2e5aaf078ebc9n, 0x14f994a4c5259381n];
    for (let i = 0; i < name.length; i += 8) {
        let word = 0n;
        for (let j = Math.min(i + 8, name.length); j > i; --j) word = (word << 8n) | BigInt(name.charCodeAt(j - 1));
        state[i >> 3] = diffuse(state[i >> 3] ^ word);
    }
    return diffuse(state[0] ^ state[1] ^ state[2] ^ state[3] ^ BigInt(name.length));
}

/** A literal base name for user input and key derivation. Zero means invalid. */
export function accountNumber(name: string): bigint {
    if (!isAccountName(name)) return 0n;
    const payload = compress(name);
    return payload === undefined ? tag | ((seaHash(name) & mask) << 8n) : payload << 8n;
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
