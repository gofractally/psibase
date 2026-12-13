// THE SWEEP, AS THIS PAGE RUNS IT (packages/local/XFiles/XFILES.md, "The sweep of blocks no root names"): at each
// host the signed-in account lists as its own, the blocks no root names are dropped by the account's ordinary
// signed order, at most once a day a host from this device.
//
// WHEN IT LAST SWEPT IS KEPT ON THE DEVICE ONLY, never in the account's files: writing a setting is a transaction
// the person's fuel pays for, and bookkeeping nobody asked for does not make one. The cost: two devices may each
// sweep the same host on the same day, and the second finds nothing to drop.
//
// NOBODY IS ASKED ANYTHING BY IT. A host that is not on the person's list for Files, a locked vault, a host that
// does not answer: that host is left for the next time, and nothing is said.
import { sweepDue } from "@psibase/host-stores";

/** The device's own note of when each host was last swept for an account: `{ "<domain>": <ms> }`. */
export type Swept = Record<string, number>;
export type Kept = Pick<Storage, "getItem" | "setItem">;

export const sweptKey = (account: string) => `files.swept.${account}`;

export const readSwept = (kept: Kept, account: string): Swept => {
    try {
        const said: unknown = JSON.parse(kept.getItem(sweptKey(account)) ?? "null");
        if (!said || typeof said !== "object" || Array.isArray(said)) return {};
        return Object.fromEntries(Object.entries(said).filter((entry): entry is [string, number] => typeof entry[1] === "number" && Number.isFinite(entry[1]) && entry[1] > 0));
    } catch {
        return {};
    }
};

export type Pass = {
    account: string;
    /** The domains of the hosts the account lists as its own. */
    domains(): Promise<string[]>;
    /** One host swept: how many blocks went. */
    sweep(domain: string): Promise<number>;
    kept: Kept;
    now(): number;
};
export type Swept1 = { domain: string; state: "swept"; dropped: number } | { domain: string; state: "not-due" } | { domain: string; state: "left"; why: string };

/**
 * One pass: each of the account's hosts that is due, one after another. What was swept is noted on the device
 * after each host (a pass cut short keeps what it did); a host that is no longer on the list is forgotten.
 */
export const sweepPass = async (pass: Pass): Promise<Swept1[]> => {
    let domains: string[];
    try {
        domains = await pass.domains();
    } catch {
        return [];
    }
    const was = readSwept(pass.kept, pass.account);
    const swept: Swept = Object.fromEntries(Object.entries(was).filter(([domain]) => domains.includes(domain)));
    const note = () => {
        try {
            pass.kept.setItem(sweptKey(pass.account), JSON.stringify(swept));
        } catch {
            // Not noted: this device sweeps that host again next time, and finds nothing.
        }
    };
    const done: Swept1[] = [];
    for (const domain of domains) {
        if (!sweepDue(swept[domain] ?? 0, pass.now())) {
            done.push({ domain, state: "not-due" });
            continue;
        }
        try {
            const dropped = await pass.sweep(domain);
            swept[domain] = pass.now();
            note();
            done.push({ domain, state: "swept", dropped });
        } catch (e) {
            done.push({ domain, state: "left", why: e instanceof Error ? e.message : String(e) });
        }
    }
    if (Object.keys(was).some((domain) => !(domain in swept))) note();
    return done;
};

/** When the page has nothing to do (or after `ms` at the latest). Returns how to call it off. */
export const whenIdle = (run: () => void, ms = 10_000): (() => void) => {
    const w = window as unknown as { requestIdleCallback?: (cb: () => void, o: { timeout: number }) => number; cancelIdleCallback?: (id: number) => void };
    if (w.requestIdleCallback) {
        const id = w.requestIdleCallback(run, { timeout: ms });
        return () => w.cancelIdleCallback?.(id);
    }
    const id = setTimeout(run, Math.min(ms, 3_000));
    return () => clearTimeout(id);
};
