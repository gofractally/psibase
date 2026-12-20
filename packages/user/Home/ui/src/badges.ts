// HOME · THE APPS' BADGES, FOLLOWED: the count each app says for its icon, and the one list of what the apps would tell
// the person now ("Alerts", by the account's name).
//
// EVERY APP SAYS ITS BADGE IN ONE FORM (rust/psibase_client_plugin/src/badge.rs), and the pages' library reads it
// (common-lib badge.ts): `followBadge` for one app's channel, `mergeNotices` for the one list, `placeOf` for what a
// press opens. Nothing of that is written again here. This file is who is followed, and what a person is shown:
//   - ONE FOLLOWER FOR EACH APP HANDED IN (`follow`), for the account signed in. Nobody signed in: nobody is followed
//     and nothing is asked. Another account: every follower of the one before is stopped and its picture is gone
//     before anything of the next is shown. An app that is handed in no longer is followed no longer.
//   - NOBODY IS FOLLOWED UNTIL THE CHAIN'S TIME IS KNOWN (`known`). A notice cannot be placed in time without it, and
//     a count with no alerts would be half a picture: until the page is told a time no app is asked or listened to,
//     and nothing is shown, not a count and not a bell that would say there are no alerts.
//   - THE COUNT on an app's icon is the app's own number (`counts`).
//   - THE LIST is every followed app's notices as one, newest first (`rows`). A row leaves when its app stops saying
//     it, never by being seen.
//   - NOT SEEN (`unseen`, the number by the bell): the notices above each app's `seen` mark. OPENING THE LIST IS
//     SEEING (`opened`): every app's mark moves up to its newest notice listed, and is kept on the device, so the
//     number stays cleared after the page is loaded again. What was not seen when the list was opened, and what
//     comes while it is open, is drawn as new for as long as the list stays open (`fresh`).
//   - HOW LONG AGO a notice is, is counted against THE CHAIN'S TIME as the page was last told it (`chainTime`), never
//     the device's clock. A newer time has each follower read again what its app last said (a notice held back
//     until then is given), AND WHERE THE LIST STANDS OPEN AND A NOTICE IN IT THEN SAYS ANOTHER AGE ("now" is "1m")
//     WHOEVER DRAWS IS TOLD: an open list goes on saying how long ago by the chain's time, with nothing pressed. A
//     list that is put away is right when it is opened. Nothing here counts time itself: the page is told a later
//     time by its plugin's events, or reads one at a moment.
//   - WHOEVER DRAWS IS TOLD ONLY WHEN WHAT A PERSON IS SHOWN IS ANOTHER (`subscribe`): a block that changes no text
//     shown, and a value said again as it was, tell nobody.
//   - WHAT IS NEW at a step of an app's follower is handed on, once (`announce`): the system's notifications are
//     raised from it (notify-core.ts), and nothing of that is decided here.
//   - A NODE THAT TELLS THE PAGE OF NO BLOCK (it is at its limit, or the connection to it is lost: `chainTime` says
//     the time is not followed, and `notLive` says so to whoever draws). Nothing comes by itself then: no block's
//     time, no app's event. WHAT IS SHOWN IS BROUGHT UP TO DATE AT A MOMENT (`moment`), AND AT NOTHING ELSE: the
//     page's start for whoever is signed in and another account in use (`follow`), the list opened (`opened`), an
//     app brought forward (the page says it). At a moment the head's time is read once (hooks.ts `moment`), and when
//     it was, EACH FOLLOWED APP IS ASKED `badge` AGAIN, one call each: an app whose ask is under way, or that was
//     asked at this very moment, is not asked a second time. Its picture stays as it is until the answer, and what
//     is above its mark then is new, as ever. While the time is followed a moment asks nothing of anybody.
// NO TIMER, AND NO SECOND ASK WHILE THE APPS' EVENTS COME: what changes anything here is an app's value, the chain's
// time, or the person's own doing (a press, a moment).
// AN ACCOUNT IS COMPARED BY ITS NUMBER, never as text: two spellings of one account are one account.
import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { accountNumberFromString } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { type BadgeChannel, type BadgeFollower, type BadgeNotice, type BadgePicture, type BadgeRefusal, followBadge, mergeNotices, placeOf } from "../../../CommonApi/common/packages/common-lib/src/badge";
import { MARKS_KEY, type Marks, agoOf, marksOf, unseenOf, withMarks } from "./badge-core";
import type { Watch } from "./hooks";

/** One line of the list of alerts, as Home draws it: whose it is, the app's two lines, and how long ago. */
export type AlertRow = {
    app: string;
    /** The notice's id, in digits (a 64-bit number): with the app, what a press names. */
    id: string;
    title: string;
    text: string;
    ago: string;
    /** Not seen when the list was opened, or come while it is open. */
    fresh: boolean;
};

export type BadgesDeps = {
    /** The way to `app`'s client plugin as that app's own view (hooks.ts `badgeChannel`). */
    channel(app: string): BadgeChannel;
    /** The chain's time, in seconds: the newest block the page was told of, and whether later ones come by themselves (hooks.ts `chainTime`). */
    chainTime: Watch<number>;
    /** A moment: where the time is not followed it is read once; whether it was (hooks.ts `moment`). None: a page whose time is always followed. */
    moment?(): Promise<boolean>;
    /** What this device keeps for an account on this chain (badge-core.ts `marksOf`, `withMarks`). */
    kept: { read(account: string): Map<string, Marks>; write(account: string, marks: ReadonlyMap<string, Marks>): void };
    /** An app's own origin, as `location.origin` gives one. */
    origin(app: string): string;
    /** Handed the notices of `app` that are NEW at a step of its follower (its `announced`), newest first, once: for whoever raises the system's notifications (notify-core.ts). */
    announce?(app: string, notices: readonly BadgeNotice[]): void;
};

export type Badges = ReturnType<typeof badges>;

const sameAccount = (a: string, b: string): boolean => {
    if (a === b) return true;
    const [one, other] = [accountNumberFromString(a), accountNumberFromString(b)];
    return one !== 0n && one === other;
};
const keyOf = (app: string, id: bigint) => `${app} ${id}`;
/** What is held of one followed app: its follower and what it last showed; the moment its `badge` was last asked at, and how many of its asks are under way. */
type Followed = { follower?: BadgeFollower; picture?: BadgePicture; drawn?: string; at: number; under: number };
/** What a person is shown of a picture, as one text: two pictures that draw the same are the same text. */
const drawnOf = (picture: BadgePicture): string => JSON.stringify([picture.count, picture.refused ?? "", picture.notices.map((notice) => [String(notice.id), notice.at, notice.title, notice.text])]);

/**
 * WHAT A DEVICE KEEPS OF THE BADGES (badge-core.ts), in `storage` under `MARKS_KEY`, for the chain `chain`: for each
 * account, by app, how far it was shown and seen. AN ACCOUNT IS KEPT UNDER ITS NUMBER, so two spellings of one account
 * have one set of marks. A browser that keeps nothing: the marks last as long as the page.
 */
export const keptMarks = (storage: Pick<Storage, "getItem" | "setItem">, chain: string): BadgesDeps["kept"] => {
    const numberOf = (account: string) => accountNumberFromString(account);
    return {
        read(account) {
            try {
                const number = numberOf(account);
                return number === 0n ? new Map() : marksOf(storage.getItem(MARKS_KEY), chain, String(number), (app) => appNamePattern.test(app));
            } catch {
                return new Map();
            }
        },
        write(account, marks) {
            try {
                const number = numberOf(account);
                if (number !== 0n) storage.setItem(MARKS_KEY, withMarks(storage.getItem(MARKS_KEY), chain, String(number), marks));
            } catch {
                // (Nothing is kept: the number by the bell comes back when the page is loaded again.)
            }
        },
    };
};

export const badges = (deps: BadgesDeps) => {
    let account: string | null = null;
    /** Who is signed in, and the apps handed in for them: followed once the chain's time is known. Undefined: nobody is signed in. */
    let wanted: { as: string; apps: readonly string[] } | undefined;
    const following = new Map<string, Followed>();
    /** How many moments there were: an app's ask is marked with the count as it is made. (A count, not a time: no clock is read.) */
    let moments = 0;
    /** The chain's time is not followed: what is shown is as of the last moment. */
    let asOf = false;
    let marks = new Map<string, Marks>();
    /** The chain's time as last told; undefined: not told yet. */
    let time: number | undefined;
    let timeOff: (() => void) | undefined;
    /** The watch of the chain's time is being opened by `follow`, which goes on from what it is told at once. */
    let opening = false;
    /** The list is open; and the notices that are drawn as new while it is. */
    let open = false;
    const fresh = new Set<string>();
    const subs = new Set<() => void>();
    /** How many times whoever draws was told: so that one change tells them once. */
    let draws = 0;
    const emit = () => {
        draws++;
        for (const draw of [...subs]) draw();
    };
    /** HOW LONG AGO EACH LISTED NOTICE SAYS IT IS, by the chain's time as it is held, as one text: what a later time alone changes of what a person is shown. */
    const agesSaid = () => [...following.values()].map((of) => (of.picture?.notices ?? []).map((notice) => agoOf(notice.at, time ?? notice.at)).join(",")).join(";");
    const keep = () => {
        if (account !== null) deps.kept.write(account, marks);
    };

    /** An app's follower handed a picture: kept, its marks with it. */
    const took = (app: string, picture: BadgePicture) => {
        const of = following.get(app);
        if (!of) return;
        const drawn = drawnOf(picture);
        const another = of.drawn !== drawn;
        of.picture = picture;
        of.drawn = drawn;
        const was = marks.get(app) ?? {};
        const now: Marks = { ...was };
        if (picture.mark !== undefined) now.shown = picture.mark;
        // (What comes while the list is open is seen as it comes, and is drawn as new while the list stays open.)
        if (open && picture.notices.length) {
            for (const notice of picture.notices) if (was.seen === undefined || notice.id > was.seen) fresh.add(keyOf(app, notice.id));
            if (was.seen === undefined || picture.notices[0].id > was.seen) now.seen = picture.notices[0].id;
        }
        if (now.shown !== was.shown || now.seen !== was.seen) {
            marks.set(app, now);
            keep();
        }
        if (picture.announced.length) deps.announce?.(app, picture.announced);
        if (another) emit();
    };

    /** `app`'s follower is made: it listens, then asks `badge` once, for the account `as`, with the mark as it is kept. */
    const start = (app: string, of: Followed, as: string) => {
        const channel = deps.channel(app);
        of.follower = followBadge(
            {
                call: (method) => {
                    const asked = channel.call(method);
                    // (Marked with the moment it is asked at, and counted while it is under way: `again`.)
                    of.at = moments;
                    of.under++;
                    const over = () => void of.under--;
                    asked.then(over, over);
                    return asked;
                },
                on: (event, handler) => channel.on(event, handler),
                onSession: (handler) => channel.onSession(handler),
                // (Who the channel runs as is held against the account BY NUMBER: the follower compares texts.)
                state: () => ({ user: sameAccount(channel.state().user, as) ? as : channel.state().user }),
            },
            { account: as, mark: marks.get(app)?.shown, notAfter: () => time ?? Number.NaN },
            (picture) => took(app, picture),
        );
    };
    const unfollow = (app: string) => {
        following.get(app)?.follower?.stop();
        following.delete(app);
    };
    /**
     * WHO IS FOLLOWED IS MADE WHAT IT IS TO BE: the apps handed in, for the account signed in, once the chain's time is
     * known; nobody until then. Only what changed is started or stopped. Whether anything was.
     */
    const sync = (): boolean => {
        const { as, apps } = wanted !== undefined && time !== undefined ? wanted : { as: "", apps: [] };
        let changed = false;
        // (An app that is followed no longer keeps its marks: followed again, what it said meanwhile is new, and what was seen stays seen.)
        for (const app of [...following.keys()]) {
            if (apps.includes(app)) continue;
            unfollow(app);
            changed = true;
        }
        for (const app of apps) {
            if (following.has(app)) continue;
            changed = true;
            const of: Followed = { at: moments, under: 0 };
            following.set(app, of);
            start(app, of, as);
        }
        return changed;
    };
    /**
     * EACH FOLLOWED APP IS ASKED AGAIN, for the moment numbered `since`: its follower is made anew (it asks `badge`
     * once, with the mark as it is kept). NOT an app that was asked at that moment or after it, and not one whose ask
     * is under way: no moment makes a second call of the same app. What an app showed stays until its answer.
     */
    const again = (since: number) => {
        if (wanted === undefined || time === undefined) return;
        for (const [app, of] of following) {
            if (of.at >= since || of.under > 0) continue;
            of.follower?.stop();
            start(app, of, wanted.as);
        }
    };
    /**
     * A MOMENT, numbered `since`: where the chain's time is not followed it is read once (hooks.ts `moment`), and
     * when it was, the apps are asked again. Nobody signed in: nothing is asked of anybody.
     */
    const atMoment = (since: number) => {
        if (wanted === undefined || !deps.moment) return;
        void deps.moment().then(
            (read) => {
                if (read) again(since);
            },
            () => undefined,
        );
    };
    const timeOn = () => {
        timeOff ??= deps.chainTime((told) => {
            if (typeof told.data !== "number" || Number.isNaN(told.data)) return;
            // (Whether later times come by themselves: where that is another, whoever draws is told.)
            const turned = asOf === told.followed;
            asOf = !told.followed;
            // (The chain's time goes on and never back: what is not later than what was told is not news.)
            if (time !== undefined && told.data <= time) return void (turned && !opening && emit());
            const first = time === undefined;
            // (What the list says of each notice's age, by the time held until now.)
            const ages = first ? "" : agesSaid();
            time = told.data;
            if (first) {
                // (THE TIME IS KNOWN FROM HERE ON: the apps are followed, and whoever draws is told there is something to draw.)
                if (opening) return;
                sync();
                return emit();
            }
            // (Each follower reads again what its app last said: whoever draws is told where that shows something else.)
            const drawn = draws;
            for (const of of [...following.values()]) of.follower?.again();
            // (AND WHERE THE LIST STANDS OPEN AND A NOTICE IN IT SAYS ANOTHER AGE BY THE LATER TIME, "now" being "1m": no
            // app said anything, so nothing else tells whoever draws, and the list would say "now" for ever. Told once:
            // not again where a follower told them just now. A later time that changes no text shown tells nobody; a
            // list that is put away is drawn with the ages of then when it is opened.)
            if (!opening && (turned || (open && draws === drawn && agesSaid() !== ages))) emit();
        });
    };

    return {
        /**
         * WHO IS SIGNED IN (null: nobody) AND THE APPS TO FOLLOW FOR THEM: the apps the person added whose switch is on.
         * Called whenever either may have changed; only what changed is started or stopped, and whoever draws is told
         * only where something was.
         */
        follow(who: string | null, apps: readonly string[]) {
            const another = who === null || account === null ? who !== account : !sameAccount(who, account);
            let changed = another;
            // (ANOTHER ACCOUNT IN USE, or the page's start for whoever is signed in, IS A MOMENT: the apps asked just below are asked at it.)
            const since = another && who !== null ? ++moments : undefined;
            if (another) {
                for (const app of [...following.keys()]) unfollow(app);
                fresh.clear();
                open = false;
                account = who;
                marks = who === null ? new Map() : deps.kept.read(who);
            }
            wanted = who === null ? undefined : { as: who, apps: [...apps] };
            if (who === null) {
                timeOff?.();
                timeOff = undefined;
            } else {
                // (The time may be told at once, as its watch is opened: the apps are followed just below either way.)
                opening = true;
                timeOn();
                opening = false;
            }
            if (sync()) changed = true;
            if (changed) emit();
            if (since !== undefined) atMoment(since);
        },
        /**
         * WHETHER THE BADGES CAN BE SHOWN: somebody is signed in, and the chain's time is known. Until then nothing of
         * any app is said: no count, no alert, and no bell that would say there are none.
         */
        known(): boolean {
            return account !== null && time !== undefined;
        },
        /**
         * WHAT IS SHOWN IS AS OF THE LAST MOMENT, NOT LIVE: the node tells this page of no block (hooks.ts `chainTime`,
         * `followed`), so nothing here changes by itself. For whoever draws the list: its title carries the sign.
         */
        notLive(): boolean {
            return account !== null && time !== undefined && asOf;
        },
        /** A MOMENT, said by the page: an app was opened or brought forward. (The page's start, another account and the list opened are moments said here: `follow`, `opened`.) */
        moment() {
            atMoment(++moments);
        },
        /** The count each app says, by app: only the apps that have one. */
        counts(): Record<string, number> {
            return Object.fromEntries([...following].flatMap(([app, of]) => (of.picture && of.picture.count > 0 ? [[app, of.picture.count] as const] : [])));
        },
        /** How many notices the person has not seen. */
        unseen(): number {
            let sum = 0;
            for (const [app, of] of following) sum += unseenOf(of.picture?.notices ?? [], marks.get(app)?.seen);
            return sum;
        },
        /** The list of alerts as it is now: every followed app's notices as one, newest first. */
        rows(): AlertRow[] {
            const said = [...following].flatMap(([app, of]) => (of.picture?.notices.length ? [{ app, notices: of.picture.notices }] : []));
            return mergeNotices(said).map((notice) => ({ app: notice.app, id: String(notice.id), title: notice.title, text: notice.text, ago: agoOf(notice.at, time ?? notice.at), fresh: fresh.has(keyOf(notice.app, notice.id)) }));
        },
        /** THE PERSON OPENED THE LIST: what it lists is seen from here on, and what was not seen until now is drawn as new while it stays open. */
        opened() {
            open = true;
            let moved = false;
            for (const [app, of] of following) {
                const notices: readonly BadgeNotice[] = of.picture?.notices ?? [];
                if (!notices.length) continue;
                const was = marks.get(app) ?? {};
                for (const notice of notices) if (was.seen === undefined || notice.id > was.seen) fresh.add(keyOf(app, notice.id));
                if (was.seen !== undefined && notices[0].id <= was.seen) continue;
                marks.set(app, { ...was, seen: notices[0].id });
                moved = true;
            }
            if (moved) keep();
            emit();
            // (And it is a moment: where nothing comes by itself, what the list shows is brought up to date.)
            atMoment(++moments);
        },
        /** The list was put away: nothing is drawn as new the next time. */
        closed() {
            if (!open) return;
            open = false;
            fresh.clear();
            emit();
        },
        /**
         * THE ADDRESS A PRESS ON THE NOTICE `id` OF `app` OPENS: the notice's place inside the app's own address
         * (common-lib `placeOf`). Null: the app says that notice no longer, or it has no place at the app's origin;
         * nothing opens.
         */
        place(app: string, id: string): string | null {
            const notice = following.get(app)?.picture?.notices.find((one) => String(one.id) === id);
            return notice ? placeOf(deps.origin(app), notice.path) : null;
        },
        /** For whoever builds an app: which followed apps said something that was refused, and the member that is not the form's. A person is shown nothing of it. */
        refused(): Record<string, BadgeRefusal> {
            return Object.fromEntries([...following].flatMap(([app, of]) => (of.picture?.refused ? [[app, of.picture.refused] as const] : [])));
        },
        /** Told whenever what a person is shown may have changed. The function returned stops it. */
        subscribe(draw: () => void) {
            subs.add(draw);
            return () => void subs.delete(draw);
        },
    };
};
