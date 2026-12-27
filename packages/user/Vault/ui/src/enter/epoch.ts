import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
// An account's EPOCH in this browser: a number that only goes up, raised
// when the account is signed out of the browser everywhere or when keys of
// its vault are destroyed. A grant carries the epoch it was made at; a
// frame drops a grant that is behind (gofractally/psibase#2334, section 4).
//
// It has to be readable from every partition, and nothing a frame stores
// is. PROVISIONAL: it is kept in a cookie on the vault's host
// (`__Host-VE-<account>`), written and read by script. It is not a secret,
// and a cookie that is missing or cannot be read counts as "behind", so a
// failure to read it costs a hop and gives nothing away. Where the epoch
// lives (this cookie, or the node's storage for the user) is still an open
// question of the design; this is the one place that would change.
const NAME = accountNamePattern;
const cookieOf = (account: string) => `__Host-VE-${account}`;
/** 400 days: as long as a browser keeps a cookie. Renewed whenever it is read by the vault's own page. */
const KEEP_S = 400 * 24 * 60 * 60;

/** The present epoch of every account this browser has one for. */
export const epochs = (): Record<string, number> => {
    const found: Record<string, number> = {};
    let cookies = "";
    try {
        cookies = document.cookie;
    } catch {
        return found;
    }
    for (const part of cookies.split(";")) {
        const [name, value] = part.trim().split("=");
        if (!name?.startsWith("__Host-VE-") || !/^\d{1,9}$/.test(value ?? "")) continue;
        const account = name.slice("__Host-VE-".length);
        if (NAME.test(account)) found[account] = Number(value);
    }
    return found;
};

const write = (account: string, epoch: number) => {
    document.cookie = `${cookieOf(account)}=${epoch}; Path=/; Secure; SameSite=Strict; Max-Age=${KEEP_S}`;
};

/** The account's present epoch, made 1 if it has none yet: what a new grant is made at. */
export const presentEpoch = (account: string): number => {
    if (!NAME.test(account)) throw new Error("not an account name");
    const now = epochs()[account] ?? 1;
    write(account, now);
    const kept = epochs()[account];
    if (kept !== now) throw new Error("This browser did not keep what the vault has to remember about the account.");
    return now;
};

/**
 * Every grant made for the account before now stops standing. THE ANSWER IS WHETHER IT DOES, read back from the
 * browser as `presentEpoch` reads its own write back: a browser that did not keep the cookie leaves the epoch where it
 * was, and every copy made before now stands on. False too for a name that is no account's.
 */
export const raiseEpoch = (account: string): boolean => {
    if (!NAME.test(account)) return false;
    const next = (epochs()[account] ?? 1) + 1;
    write(account, next);
    return (epochs()[account] ?? 0) >= next;
};
