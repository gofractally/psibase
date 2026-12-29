// WHAT THE DOCK KEEPS ON THIS DEVICE IS FILED BY NETWORK.
//
// A network's host name can come to stand for ANOTHER CHAIN: a test network is replaced by a real one under the same
// name and certificate, and the browsers that used the first meet the second with everything they kept. A name used
// on both chains is not the same account, and an app's name may be another service there. Kept by account name
// alone, the first chain's desk, its list of apps, what was allowed an app BY THE APP'S NAME, and the settings copy
// would be handed to whoever makes that name on the second; and the settings' first load WRITES a device's copy into
// an account that has no file yet (common-lib settings.ts `load`), as a transaction nobody is asked for.
//
// SO EVERY ITEM THAT IS ABOUT AN ACCOUNT, OR ABOUT WHAT A PERSON ARRANGED, CARRIES THE CHAIN'S ID IN ITS NAME, the
// whole id (`filedName`), and is read and written through ONE DOOR (`deviceStores`): the dock's page takes its two
// stores from there and names no storage of the browser for such an item.
//
//   this device (`local`):  the desks, the icons the apps told, each account's copy of its settings, the notes of
//                           what was dropped for an app that is gone, the network's starting grid, and where the
//                           installed app was put away;
//   this tab (`tab`):       the role an account was in, and the accounts the tab was taken to the passkey for.
//
// UNTIL THIS LOAD'S ID IS IN, AND WHERE IT IS NOT HAD IN THIS LOAD: every read through the door says "nothing kept"
// and every write does nothing. The dock runs with what it starts with and keeps nothing; no name without an id
// stands in.
//
// NOTHING OF BEFORE IS READ, AND NOTHING OF IT IS ERASED. An item under a name with no id was kept before this rule
// and may be another chain's: no reader of such a name is left, so it is never read again, and it is left where it
// is. The cost: on each chain a browser's desk and device copy start once from nothing (the settings come back from
// the account's own file where it has one).
//
// WHERE THE ID COMES FROM: the node, asked at the dock's own host beside each asking of who is signed in
// (`chainAsker`), past the browser's cache. Nothing else tells the dock which chain it is on.
import type { Timer } from "./reach";

/**
 * THE CHAIN'S ID AS IT IS KEPT IN A NAME: its 32 bytes as 64 hex letters, small. The node says them in capitals;
 * either is taken. Anything else (not a text, fewer or more letters, a letter that is no hex digit) is no id.
 */
export const chainIdOf = (said: unknown): string | undefined => (typeof said === "string" && /^[0-9a-fA-F]{64}$/.test(said) ? said.toLowerCase() : undefined);

/** THE ONE FUNCTION that makes the name an item is kept under on a network: the item's own name, then the chain's whole id. */
export const filedName = (id: string, name: string): string => `${name}@${id}`;

/** A store of the browser, as far as the dock uses one. */
export type Kept = Pick<Storage, "getItem" | "setItem" | "removeItem">;

/**
 * THE DOOR. `device`: the browser's two stores, each undefined where the browser gives none.
 * `took`: this load's id is in, or is not had (undefined). SAID ONCE FOR A LOAD: what is said afterwards changes
 * nothing, so nothing read under one id is ever written under another.
 */
export const deviceStores = (device: { local(): Kept | undefined; tab(): Kept | undefined }) => {
    let id: string | undefined;
    let said = false;
    const filed = (from: () => Kept | undefined): Kept => ({
        getItem: (name) => (id === undefined ? null : (from()?.getItem(filedName(id, name)) ?? null)),
        setItem: (name, text) => {
            if (id !== undefined) from()?.setItem(filedName(id, name), text);
        },
        removeItem: (name) => {
            if (id !== undefined) from()?.removeItem(filedName(id, name));
        },
    });
    return {
        took(now: string | undefined): void {
            if (said) return;
            said = true;
            id = now;
        },
        /** The network this load files under; undefined: not in yet, or not had in this load. */
        get network(): string | undefined {
            return id;
        },
        /** This device's store, by network. */
        local: filed(device.local),
        /** This tab's store, by network. */
        tab: filed(device.tab),
    };
};

/** How long one asking of the id is waited for. After that it is not had by that asking. */
export const ID_WAIT_MS = 8000;

/** The request: the node's own answer at this page's host, never the browser's copy of an earlier one. */
export const askNode =
    (fetcher: typeof fetch) =>
    (signal: AbortSignal): Promise<unknown> =>
        fetcher("/common/chainid", { cache: "no-store", signal }).then((reply) => (reply.ok ? reply.json() : undefined));

const clock: Timer = { set: (fn, ms) => setTimeout(fn, ms), clear: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>) };

/**
 * THE ID IS ASKED BESIDE EACH ASKING OF WHO IS SIGNED IN (`beside`): the answer of that asking is given on only when
 * this asking's id is in too, so the dock never starts as an account before it knows where that account's things
 * are filed. One asking is NOT HAD where the request fails, the node does not answer with a well-made id
 * (`chainIdOf`), or nothing comes in `ID_WAIT_MS` (the request is then given up). An id that was had is the load's:
 * it is not asked again. Two askings of who is signed in that are under way together wait for ONE request.
 */
export const chainAsker = (ask: (signal: AbortSignal) => Promise<unknown>, timer: Timer = clock) => {
    let id: string | undefined;
    let underWay: Promise<string | undefined> | undefined;
    const once = (): Promise<string | undefined> =>
        new Promise((done) => {
            const stop = new AbortController();
            let over = false;
            const end = (said: string | undefined) => {
                if (over) return;
                over = true;
                timer.clear(waiting);
                done(said);
            };
            const waiting = timer.set(() => {
                stop.abort();
                end(undefined);
            }, ID_WAIT_MS);
            Promise.resolve()
                .then(() => ask(stop.signal))
                .then(
                    (said) => end(chainIdOf(said)),
                    () => end(undefined),
                );
        });
    return {
        beside<A>(asking: Promise<A>): Promise<A> {
            const mine =
                id !== undefined
                    ? Promise.resolve(id)
                    : (underWay ??= once().then((said) => {
                          underWay = undefined;
                          return (id ??= said);
                      }));
            return Promise.all([asking, mine]).then(([answer]) => answer);
        },
        /** The load's id as far as it was had. */
        get id(): string | undefined {
            return id;
        },
    };
};

/**
 * THE DOCK STARTS AS NOBODY AND AS NO ACCOUNT BEFORE THE ID'S OUTCOME IS IN.
 *
 * `said(who)`: the node said who is signed in (told whenever it does; null: nobody). Before the outcome nobody is
 * started: the word is held and the id is asked beside it. When an asking's outcome is in, `filed(id)` is told ONCE
 * (the id, or undefined where it was not had: the moment what was kept on this network is read) and THEN `start`,
 * once, with the LAST word held. From then on each word goes to `start` as it comes.
 * `answered(who)`: an asking of who is signed in that had the id asked beside it (`beside`) is answered. Its word is
 * the older one: a word held meanwhile is started as; it is started as only where nothing was said and nothing is
 * started yet.
 */
export const startGate = (asker: { beside<A>(asking: Promise<A>): Promise<A>; readonly id: string | undefined }, on: { filed(id: string | undefined): void; start(who: string | null): void }) => {
    let filed = false;
    let begun = false;
    let held: { who: string | null } | undefined;
    const open = (otherwise?: { who: string | null }) => {
        if (!filed) {
            filed = true;
            on.filed(asker.id);
        }
        const now = held ?? (begun ? undefined : otherwise);
        held = undefined;
        if (!now) return;
        begun = true;
        on.start(now.who);
    };
    return {
        said(who: string | null): void {
            if (filed) {
                begun = true;
                return on.start(who);
            }
            held = { who };
            void asker.beside(Promise.resolve()).then(() => open());
        },
        answered(who: string | null): void {
            open({ who });
        },
    };
};
