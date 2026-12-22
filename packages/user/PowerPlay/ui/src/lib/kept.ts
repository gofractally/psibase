// THE SESSION'S COUNTS, KEPT FOR THIS TAB so that loading the page again goes on counting: the proofs and
// shares the chain took of an account, the points, and the tries a second the device last made. "This session" is this tab: a new tab starts at
// nothing. They are figures of the page's own game and worth nothing; nothing that is paid depends on
// them. (What IS worth something, the wins found and not yet sent, is kept by the plugin, in the host's
// storage for the device: the plugin's `keep` and `kept`, hooks/use-machine.ts.)
//
// Where the browser refuses storage they are kept while the page stays open and no longer.

/** What the browser's storage refused to take, by key. */
const refused = new Map<string, string>();

function read(key: string): unknown {
    let text = refused.get(key) ?? null;
    if (text === null) {
        try {
            text = sessionStorage.getItem(key);
        } catch {
            return null;
        }
    }
    try {
        return text === null ? null : JSON.parse(text);
    } catch {
        return null;
    }
}

function write(key: string, value: unknown) {
    const text = JSON.stringify(value);
    try {
        sessionStorage.setItem(key, text);
        refused.delete(key);
    } catch {
        refused.set(key, text);
    }
}

/** The proofs and the shares (in their units) the chain took of an account in this session. */
export type Counts = { proofs: number; shares: number };

const countsKey = (account: string) => `powerplay.session.${account}`;
const POINTS = "powerplay.session.points";
const RATE = "powerplay.session.rate";
const count = (value: unknown) => (typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : 0);

/** The account's counts of this session. Nobody's are nothing. */
export function keptCounts(account: string): Counts {
    const kept = account ? (read(countsKey(account)) as Partial<Counts> | null) : null;
    return { proofs: count(kept?.proofs), shares: count(kept?.shares) };
}

/** Adds to the account's counts of this session, and says what they are now. */
export function addCounts(account: string, proofs: number, shares: number): Counts {
    const kept = keptCounts(account);
    const now = { proofs: kept.proofs + proofs, shares: kept.shares + shares };
    write(countsKey(account), now);
    return now;
}

/** The points of this session, in their units. */
export const keptPoints = (): number => count(read(POINTS));

/** Adds to the points of this session, and says what they are now. */
export function addPoints(units: number): number {
    const now = keptPoints() + units;
    write(POINTS, now);
    return now;
}

/** The tries a second this device last made in this session; 0: none measured yet. */
export const keptRate = (): number => count(read(RATE));

/** Keeps the tries a second a spin just made, and says it. */
export function keepRate(rate: number): number {
    write(RATE, rate);
    return rate;
}
