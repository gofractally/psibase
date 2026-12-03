// GROUPS OF APPS (gofractally/psibase#2334, section 2c; the chain's part is
// gofractally/psibase#2381, which is NOT BUILT).
//
// Once a user trusts a group, an app of the group is entered as the account
// in this browser without a question on the vault's page. Trust in a group
// is the vault's, kept per browser in the vault's own storage; membership
// is the chain's, read through the vault's own host, and FAILS CLOSED: if
// it cannot be read, the app is in no group and the page asks.
//
// Today there is nothing to read: `groupOf` answers "in no group" for every
// app. It is the single place the real query will go (an exact question to
// the accounts service through `/proxy/accounts/...`: is this app in a
// group, which, and who owns it). No app is named anywhere in this code.
import * as store from "../store";

export interface Group {
    /** The group's name on the chain. */
    name: string;
    /** The account that owns it: trusting a group is trusting its owner. */
    owner: string;
}

/** The group `app` belongs to; nothing if it is in none, or if that cannot be read. */
export const groupOf = async (_app: string): Promise<Group | undefined> => undefined;

interface Trusted {
    id: "trusted-groups";
    /** `${chain hex}:${group}` -> the owner it had when it was trusted. */
    groups: Record<string, string>;
}

/** Whether this browser's vault trusts `group` on `chain` (hex), as owned by the account that owns it now. */
export const trusts = async (chain: string, group: Group): Promise<boolean> =>
    (await store.getRecord<Trusted>("trusted-groups"))?.groups[`${chain}:${group.name}`] === group.owner;

/** The user pressed, on the vault's own page, to trust `group`. */
export const trust = async (chain: string, group: Group): Promise<void> => {
    const kept = (await store.getRecord<Trusted>("trusted-groups")) ?? { id: "trusted-groups", groups: {} };
    kept.groups[`${chain}:${group.name}`] = group.owner;
    await store.putRecord(kept);
};

/** The user stopped trusting it: later entries ask again. (Grants already placed stand until they are dropped.) */
export const distrust = async (chain: string, group: string): Promise<void> => {
    const kept = await store.getRecord<Trusted>("trusted-groups");
    if (!kept) return;
    delete kept.groups[`${chain}:${group}`];
    await store.putRecord(kept);
};

/** Whether `app` is entered without a question because it is of a group this browser's vault trusts. */
export const enteredByGroup = async (chain: string, app: string): Promise<boolean> => {
    try {
        const group = await groupOf(app);
        return group !== undefined && (await trusts(chain, group));
    } catch {
        return false;
    }
};
