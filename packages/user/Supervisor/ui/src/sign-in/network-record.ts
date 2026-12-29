/**
 * WHICH NETWORK THIS BROWSER'S SIGN-IN DATA BELONGS TO, AND WHAT IS FORGOTTEN WHEN IT IS ANOTHER ONE.
 *
 * The sign-in page records the chain's id the first time it runs in a copy of this browser's storage, and compares
 * it at every load. What the browser remembered is forgotten ONLY WHEN A DIFFERENT CHAIN IS RECORDED: the node was
 * started again on a new chain at the same address.
 *
 * NO RECORD IS NOT ANOTHER NETWORK. A copy of the storage in which this page never ran has none: a browser that keeps
 * storage per top-level page (Safari) gives the sign-in page framed in Home ("Account & keys") Home's copy, where the
 * record was never written, while the person's on-device tables (contacts, a wallet's approvals) are in that very
 * copy. The id is then recorded and nothing is forgotten. Nothing of another chain can be read as this chain's
 * through it: the host's on-device rows are filed under the chain's id (host/storage-keys.ts), and an account the
 * device record names is checked against the chain before it is offered (`verifyRemembered`).
 *
 * WHAT IS FORGOTTEN IS THE SESSION, AND NOTHING THE APPS SAVED IS ERASED (`settleSwitch`). What the sign-in pages
 * remembered of accounts goes, and the host's own session part (host/storage-keys.ts `forgetHostSession`: its
 * records of its own running and of who was here). WHAT THE PERSON AND THEIR APPS SAVED ON THE DEVICE STAYS: the
 * plugins' tables, the list of outside hosts, the background switches, the log of what was sent. All of it is filed
 * by chain id and is never read on another chain, so its staying shows nothing of the old chain on the new one;
 * and erasing what is kept on a device is the person's own, explicit act ("Erase what this browser kept"), never
 * something a node's answer does. That matters most on a network that is kept: one wrong answer to the question
 * "which chain is this" must not cost a person the device's history of the real network.
 */
import { type HostKept, forgetHostSession } from "../host/storage-keys";

export type NetworkRecord = Pick<Storage, "getItem" | "setItem">;

/**
 * Records `id` under `key`; `forget` is called (and waited for) before that, only where another id was recorded.
 * Answers whether the network changed.
 */
export const settleNetwork = async (store: NetworkRecord, key: string, id: string, forget: () => Promise<void> | void): Promise<boolean> => {
    const known = store.getItem(key);
    if (known === id) return false;
    const changed = known !== null;
    if (changed) await forget();
    store.setItem(key, id);
    return changed;
};

/**
 * THE ID'S WRITTEN FORM IN THE RECORD: 64 small hex letters, for the chain id's 32 bytes. THE ONE FUNCTION THE
 * RECORD'S WRITER USES (`settleSwitch`): the record is compared as text, so an id written another way by a later
 * build (capitals, a prefix, another length) would read as another network on a network that was kept, and the
 * switch would fire. What is not 32 bytes is no chain id and is not written: it throws.
 */
export const idAsRecorded = (chainId: Uint8Array): string => {
    if (chainId.length !== 32) throw new Error("Unexpected network id.");
    return Array.from(chainId, (b) => b.toString(16).padStart(2, "0")).join("");
};

/** What the switch is given by the page. */
export type SwitchDoors = {
    record: NetworkRecord;
    key: string;
    /** The chain's id, 32 bytes, asked of the node itself (passkey.ts `fetchChainId`). */
    chainId(): Promise<Uint8Array>;
    /** Forgets what the sign-in pages themselves remembered of accounts on the chain that was recorded. */
    signIn(): Promise<void> | void;
    /** The host's kept parts (host/storage-keys.ts); this browser's, where none is given. */
    kept?: HostKept;
};

/**
 * THE SWITCH: the chain's id is asked and settled against the record. Where ANOTHER chain was recorded, the session
 * is forgotten: the sign-in pages' part, then the host's (`forgetHostSession`), AND NOTHING ELSE OF THE HOST'S: no
 * row, no outside host, no background switch, no line of the log of what was sent and no table is removed (the head
 * of this file says why). Where the id cannot be had (the node is unreachable, or what it said is no chain id)
 * there is nothing to compare: nothing is forgotten and nothing recorded.
 * Answers whether the network changed.
 */
export const settleSwitch = async (doors: SwitchDoors): Promise<boolean> => {
    let id: string;
    try {
        id = idAsRecorded(await doors.chainId());
    } catch {
        return false;
    }
    return settleNetwork(doors.record, doors.key, id, async () => {
        await doors.signIn();
        await forgetHostSession(doors.kept);
    });
};

/**
 * THE SWITCH FOR ONE LOAD OF THE PAGE. A load settles it more than once (first where an arrival is taken up, then
 * at the page's start proper), and a later settling finds this chain recorded and answers "no change": true of the
 * record, not of the load. `changed` is whether ANY settling of this load found another chain: once true, true.
 */
export const networkOfLoad = (doors: SwitchDoors) => {
    let changed = false;
    return {
        settle: async (): Promise<void> => {
            changed = (await settleSwitch(doors)) || changed;
        },
        get changed() {
            return changed;
        },
    };
};

/** What the first screen says where this load found another chain at this address than the one recorded. */
export const NEW_NETWORK_WORDS =
    "The network at this address is a new one since you were last here. Accounts of the one before are not on it. Your passkey still works: sign up below, and it is used for your account here.";

/**
 * WHAT THE FIRST SCREEN SAYS AS IT OPENS, if anything: what a step of this page left to be said once (`said`, at
 * most 600 letters of it); else, where this load found another chain, that; else nothing.
 */
export const openingNotice = (said: string | null, networkChanged: boolean): string | undefined => (said ? said.slice(0, 600) : networkChanged ? NEW_NETWORK_WORDS : undefined);
