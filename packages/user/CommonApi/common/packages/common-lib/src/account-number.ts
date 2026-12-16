// An account name as its binary number, and back. The one copy: the library exports it (index.ts), and a page that
// bundles it (the Supervisor, which needs this and nothing else of the key code, gofractally/psibase#2334; Home;
// Config) or a script run by node imports THIS FILE by its path. It imports nothing and touches no `window`.
// ------------------------------------------------- account name -> number
// As psibase::AccountNumber (NameEncoder<u64, 10>{36}): at most 10 characters.

const MAX_LEN = 10;
const REGULAR = 36n;
const tail = (() => {
    const t = [{ withSep: 1n, withoutSep: 0n }];
    for (let i = 1; i < MAX_LEN; ++i) {
        const withoutSep = REGULAR * t[i - 1].withSep;
        t.push({ withoutSep, withSep: t[i - 1].withoutSep + withoutSep + 1n });
    }
    return t;
})();
const charIndex = (ch: string): bigint => {
    if (ch === "-") return 0n;
    if (ch >= "0" && ch <= "9") return BigInt(ch.charCodeAt(0) - 48 + 1);
    if (ch >= "a" && ch <= "z") return BigInt(ch.charCodeAt(0) - 97 + 11);
    return -1n;
};

/** The account's binary number, or 0n if the name is not valid. */
export const accountNumber = (name: string): bigint => {
    let result = 0n;
    let maxlen = MAX_LEN;
    let allowsSep = false;
    let allowsEnd = true;
    for (const ch of name) {
        const idx = charIndex(ch);
        if (maxlen === 0 || idx < 0n || (idx === 0n && !allowsSep)) return 0n;
        if (allowsEnd) result += 1n;
        if (idx === 0n) {
            // A separator contributes nothing beyond its position.
        } else {
            result += (idx - 1n) * tail[maxlen - 1].withSep;
            if (allowsSep) result += tail[maxlen - 1].withoutSep;
        }
        allowsEnd = allowsSep = idx !== 0n;
        --maxlen;
    }
    if (!allowsEnd) return 0n;
    return result << 8n;
};


// ------------------------------------------------- number -> account name
// As psibase's `account_number_to_string` (rust/psibase_names): the inverse
// of the above, and `<name>+<n>` for a subaccount (the low byte).

const CHARS = "-0123456789abcdefghijklmnopqrstuvwxyz";
const MAX = REGULAR * tail[MAX_LEN - 1].withSep;

/** The name of an account's binary number; "" for 0 and for a number no name has. */
export const accountName = (number: bigint): string => {
    const sub = number & 0xffn;
    if (sub !== 0n) return `${accountName(number & ~0xffn)}+${sub}`;
    let value = number >> 8n;
    if (value === 0n || value > MAX) return "";
    value -= 1n;
    let name = "";
    let allowsSep = false;
    for (let maxlen = MAX_LEN; maxlen > 0; --maxlen) {
        if (allowsSep) {
            if (value === 0n) break;
            value -= 1n;
        }
        const { withSep, withoutSep } = tail[maxlen - 1];
        let idx = 0n;
        // (The separator is the first character: nothing sorts below it.)
        if (allowsSep) {
            if (value >= withoutSep) {
                value -= withoutSep;
                idx += 1n;
            }
        } else idx += 1n;
        idx += value / withSep;
        value %= withSep;
        allowsSep = idx !== 0n;
        name += CHARS[Number(idx)];
    }
    return name;
};
