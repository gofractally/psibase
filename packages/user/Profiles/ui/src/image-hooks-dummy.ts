// THE DUMMY HOOKS of the image page: the contract of image-hooks.ts answered from memory. No node, no plugin, no
// charge. The mock (image-mock.ts) and the unit tests (image-page.test.ts) are the page with these.
//
// It behaves as live queries would: every open watch is handed an answer now and at each change; what the person
// asked for shows first as `pending` and then, when `confirm` is called (or after `settleAfterMs`), as not. A change
// that costs more than the person has is refused, as a network would refuse it.
import type { Live } from "./hooks";
import { costOf, figure, nameShown } from "./image-cost";
import type { Amount, ImageHooks, ImageMine, ImagePrices, Shown, Token, Wanted } from "./image-hooks";

export type ImageDummyOptions = {
    /** The token things are paid in (PSI with four digits after the point, and no coin, where none is given). */
    paid?: { token: Token; precision: number };
    /** The person: who, and what they have of their own image. */
    mine?: Partial<Omit<ImageMine, "has">>;
    /** What the person can pay with, in the token (5,000 where none is given). */
    has?: number;
    /** The prices; `null`: nothing costs anything (a network with no prices set). */
    prices: ImagePrices | null;
    /** How many times the prices cannot be read before they can. */
    pricesUnread?: number;
    people?: Shown[];
    /** The picture the person chooses when asked; a rejection: the file was no picture. */
    pick?: () => Promise<string | null>;
    /** A change is confirmed by itself after so many milliseconds. None: by `confirm`. */
    settleAfterMs?: number;
};

export const makeImageDummy = (options: ImageDummyOptions) => {
    const paid = options.paid ?? { token: { name: "PSI", coin: "" }, precision: 4 };
    const amount = (inToken: number): Amount => ({ units: Math.round(inToken * 10 ** paid.precision), precision: paid.precision, token: paid.token });
    const free = amount(0);
    let prices: ImagePrices = options.prices ?? { picture: free, pictureChange: free, noRim: free, displayName: free };
    let unread = options.pricesUnread ?? 0;
    let confirmed: ImageMine = { account: "alice7", displayName: "", picture: "", rim: true, paid: { picture: false, noRim: false }, ...options.mine, has: amount(options.has ?? 5_000) };
    /** What the person asked for and the network has not confirmed: as it will be. */
    let unconfirmed: ImageMine | undefined;
    const people = options.people ?? [];

    const mineWatchers = new Set<(item: Live<ImageMine>) => void>();
    const priceWatchers = new Set<(item: Live<ImagePrices>) => void>();
    /** What was asked of the hooks, in order. */
    const calls: string[] = [];

    const mine = (): Live<ImageMine> => ({ pending: !!unconfirmed, followed: true, data: unconfirmed ?? confirmed });
    const priced = (): Live<ImagePrices> => (unread > 0 ? { pending: false, followed: true, error: "the prices could not be read" } : { pending: false, followed: true, data: prices });
    const tellMine = () => {
        for (const watcher of [...mineWatchers]) watcher(mine());
    };
    const tellPrices = () => {
        for (const watcher of [...priceWatchers]) watcher(priced());
    };

    /** The network has what was asked for. */
    const confirm = () => {
        if (!unconfirmed) return;
        confirmed = unconfirmed;
        unconfirmed = undefined;
        tellMine();
    };

    const hooks: ImageHooks = {
        watchMine(onItem) {
            mineWatchers.add(onItem);
            onItem(mine());
            return () => void mineWatchers.delete(onItem);
        },
        watchPrices(onItem) {
            priceWatchers.add(onItem);
            onItem(priced());
            return () => void priceWatchers.delete(onItem);
        },
        watchPeople(onItem) {
            onItem({ pending: false, followed: true, data: people });
            return () => {};
        },
        refreshPrices() {
            calls.push("refreshPrices");
            if (unread > 0) unread--;
            tellPrices();
        },
        async choosePicture() {
            calls.push("choosePicture");
            return options.pick ? options.pick() : null;
        },
        async change(wanted: Wanted) {
            calls.push(`change ${JSON.stringify({ ...wanted, picture: wanted.picture ? `picture of ${wanted.picture.length}` : "" })}`);
            if (unread > 0) throw new Error("the prices could not be read");
            const now = unconfirmed ?? confirmed;
            const cost = costOf(now, prices, wanted);
            if (cost.total > now.has.units) throw new Error(`you have ${figure(now.has)} ${now.has.token.name}`);
            const shown = nameShown(now.account, wanted.displayName);
            unconfirmed = {
                ...now,
                displayName: shown === now.account ? "" : shown,
                picture: wanted.picture,
                rim: wanted.rim,
                paid: { picture: now.paid.picture || (!!wanted.picture && wanted.picture !== now.picture), noRim: now.paid.noRim || !wanted.rim },
                has: { ...now.has, units: now.has.units - cost.total },
            };
            tellMine();
            if (options.settleAfterMs !== undefined) setTimeout(confirm, options.settleAfterMs);
        },
    };

    return {
        hooks,
        calls,
        confirm,
        /** The prices move. */
        setPrices(next: ImagePrices) {
            prices = next;
            tellPrices();
        },
        /** What the network has of the person, confirmed. */
        confirmed: () => confirmed,
        amount,
    };
};
