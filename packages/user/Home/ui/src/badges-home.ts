// HOME · THE APPS' BADGES AS HOME'S PAGE HOLDS THEM: whose are followed and of which apps, what the icons, the bell and
// its list show, and what the system is told to raise. ONE THING, made once by the page (main.ts) with the page's own
// parts handed in, so that what is decided here is tested without a page.
//
// WHOSE, AND OF WHICH APPS (`follow`, said by the page whenever what it knows may have changed; `followPlan`):
//   - THE ACCOUNT IN USE: the person, or in a role the role's account (an app's plugin answers for the account its
//     host runs as). Nobody signed in, or this device's supervisor not entered as the dock's account: nobody is
//     followed, and nothing of anybody is shown.
//   - THE APPS THE PERSON ADDED WHOSE SWITCH IS ON (badge-core.ts `followedOf`), ONCE BOTH ARE KNOWN: the apps by the
//     store's own word (`listed`; what this device kept of it from before may name an app the person removed
//     elsewhere), and the switches by the account's settings once those are the ones to go by (`settled`: their file
//     was read, or could not be; a switch the person turned off on another device is not known here before that).
//     Until then no app is asked: removed, or switched off, means that the app is asked nothing.
// WHAT IS SHOWN is the keeper's (badges.ts), and NOTHING WHILE THE CHAIN'S TIME IS NOT KNOWN: no count, no alert, and
// NO BELL (`bell` says none). A bell with no number says "nothing new", which nobody knows then.
// ON A NODE THAT TELLS THE PAGE OF NO BLOCK what is shown is as of the last MOMENT (`notLive`), and is brought up to
// date at the next: the keeper's own (the page's start, another account, the list opened) and the one the page says
// (`moment`: an app opened or brought forward).
// WHAT IS RAISED is the notifier's (notify-core.ts): for the account followed, said by its number.
// No app is named here, no clock is read, and nothing runs on a timer.
import { accountNumberFromString } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { type BadgeSwitches, followedOf } from "./badge-core";
import { badges, keptMarks } from "./badges";
import type { BadgeHooks } from "./hooks";
import { type Device, type NotifyState, keptNotify, notifier, notifyPress, notifyState } from "./notify-core";

/** What Home's page knows, of what decides whose badges are followed. */
export type FollowKnown = {
    /** The account in use: who is signed in, or in a role the role's account. Null: nobody is signed in. */
    account: string | null;
    /** This device's supervisor is not entered as the dock's account: nothing is asked as it. */
    parted: boolean;
    /** The apps the person added, in the order the store lists them. */
    apps: readonly string[];
    /** Those apps are the store's own word, not what this device kept of it from before. */
    listed: boolean;
    /** The account's switches (its settings, `badges`). */
    switches: BadgeSwitches | undefined;
    /** Those settings are the ones to go by: their file was read, or could not be, or they are this device's alone. */
    settled: boolean;
};

/** WHOSE BADGES ARE FOLLOWED (null: nobody's), AND OF WHICH APPS. */
export const followPlan = (known: FollowKnown): { who: string | null; apps: string[] } =>
    known.account === null || known.parted ? { who: null, apps: [] } : { who: known.account, apps: known.listed && known.settled ? followedOf(known.apps, known.switches) : [] };

export type HomeBadgesDeps = {
    /** The way to the apps' badges and the chain's time (hooks.ts). */
    hooks: BadgeHooks;
    /** What this device keeps: what was shown and seen (badge-core.ts), and the switch "Notifications" (notify-core.ts). */
    storage: Pick<Storage, "getItem" | "setItem" | "removeItem">;
    /** The chain, as this device tells one from another. */
    chain: string;
    /** An app's own origin, as `location.origin` gives one. */
    origin(app: string): string;
    /** The browser's `Notification`, where it has one. */
    device(): Device | undefined;
    /** Home's window is out of sight. */
    hidden(): boolean;
    /** The app's listed name, as Home draws it. */
    name(app: string): string;
    /** Home's window is brought forward. */
    focus(): void;
    /** `app` is brought forward at `place`, an address inside the app's own. */
    show(app: string, place: string): void;
};

export const homeBadges = (deps: HomeBadgesDeps) => {
    const kept = keptNotify(deps.storage);
    /** Whose badges are followed now; null: nobody's. */
    let as: string | null = null;
    /**
     * A NOTICE IS OPENED, by a press on its row of the list or on its notification: its app is brought forward at the
     * notice's place. A notice its app says no longer, or one with no place inside its app, opens nothing (`false`).
     */
    const open = (app: string, id: string): boolean => {
        const place = keeper.place(app, id);
        if (place === null) return false;
        deps.show(app, place);
        return true;
    };
    const tells = notifier({
        device: deps.device,
        switchedOff: () => kept.off(),
        hidden: deps.hidden,
        // (An account in the one text it has however it is spelled: its number.)
        who: () => (as === null ? "" : String(accountNumberFromString(as))),
        name: deps.name,
        focus: deps.focus,
        open: (app, id) => void open(app, id),
    });
    const keeper = badges({
        channel: deps.hooks.badgeChannel,
        chainTime: deps.hooks.chainTime,
        moment: () => deps.hooks.moment(),
        kept: keptMarks(deps.storage, deps.chain),
        origin: deps.origin,
        announce: (app, notices) => tells.announce(app, notices),
    });

    return {
        /** WHAT THE PAGE KNOWS NOW: whose badges are followed from here on, and of which apps (`followPlan`). */
        follow(known: FollowKnown) {
            const plan = followPlan(known);
            as = plan.who;
            keeper.follow(plan.who, plan.apps);
        },
        /** THE NUMBER BY THE BELL: the notices not seen (0: the bell alone). Undefined: NO BELL, nothing can be said of any app now. */
        bell: (): number | undefined => (keeper.known() ? keeper.unseen() : undefined),
        /** The count each app says, by app. */
        counts: () => keeper.counts(),
        /** The list of alerts as it is now. */
        rows: () => keeper.rows(),
        /** The person opened the list (seeing; and a moment), and put it away. */
        opened: () => keeper.opened(),
        closed: () => keeper.closed(),
        open,
        /** AN APP WAS OPENED OR BROUGHT FORWARD: a moment. */
        moment: () => keeper.moment(),
        /** What is shown is as of the last moment, not live: the list's title carries the sign. */
        notLive: () => keeper.notLive(),
        /** Told whenever what a person is shown may have changed. The function returned stops it. */
        subscribe: (draw: () => void) => keeper.subscribe(draw),
        /** What the switch "Notifications" shows now. */
        notifyNow: (): NotifyState => notifyState(deps.device(), kept.off()),
        /** The switch "Notifications" was pressed: the one place the browser's permission is asked for, in the press's own turn. */
        notifyPress: () => notifyPress(deps.device(), kept),
        /** For whoever looks at the page: whose badges are followed, whether they can be shown, and what is held of each app. */
        reading: () => ({ as, known: keeper.known(), notLive: keeper.notLive(), counts: keeper.counts(), unseen: keeper.unseen(), refused: keeper.refused() }),
    };
};
export type HomeBadges = ReturnType<typeof homeBadges>;
