// A STAND-IN FOR HOME, FOR AN APP'S OWN TESTS: what a person would see of the app's badge. NOT PART OF WHAT A PAGE
// SHIPS (index.ts does not export it): a test imports this file by its path.
//
//     import { homeStandIn } from "<...>/CommonApi/common/packages/common-lib/src/badge-stand-in";
//
//     // `channel`: the app's client-plugin channel, real or the app's fake. Two members are used:
//     //     call("badge") -> Promise of the badge          on("badge_changed", ({ badge }) => ...) -> the stop
//     // `notAfter`: the time, in seconds, of the newest block Home knows. A notice whose `at` is later is HELD
//     // BACK (not listed, not announced; the count stands) until `home.newestBlock(seconds)` reaches it: make it
//     // no earlier than the newest `at` the test's data has, unless that is what the test is about.
//     const home = homeStandIn(channel, { account: "alice-4821", notAfter: 1_800_000_500 });
//     await home.settled();                      // the app answered `badge`
//     expect(home.refused).toBeUndefined();      // (else: which member of the value is not the form's)
//     expect(home.count).toBe(2);                // the count on the app's icon
//     expect(home.notices.map((n) => n.title)).toEqual(["Dana Reyes", "Sam Okoro"]);   // newest first
//     expect(home.announced).toEqual([]);        // a first answer announces nothing
//     // ... the app's plugin raises `badge_changed` with a third notice ...
//     expect(home.count).toBe(3);
//     expect(home.announced.map((n) => n.text)).toEqual(["Or Thursday"]);   // announced as new, once
//     home.accountChanged("bobby-7302");         // another account: nothing of alice's is shown from here on
//
// An id is a BigInt (`7n`); a plugin's JSON says it as a number, or as digits in text above 2^53 - 1. In a fake,
// WAIT FOR `settled()` BEFORE THE FAKE RAISES AN EVENT: a real channel hands over the answer and the events in the
// order the plugin sent them, a fake that resolves a promise and calls a handler in one breath does not.
//
// It does exactly what Home's follower does, because it IS the follower (`followBadge`, badge.ts) with the account
// played here; only the record of what was shown is this file's.
import { type Badge, type BadgeChannel, type BadgeNotice, type BadgePicture, type BadgeRefusal, followBadge } from "./badge.ts";

export type { Badge, BadgeNotice, BadgePicture, BadgeRefusal };

export type HomeStandIn = {
    /** The count on the app's icon now; 0: none. */
    readonly count: number;
    /** The app's notices as listed now, newest first. */
    readonly notices: BadgeNotice[];
    /** Every notice that was announced as new, in the order announced (within one step: newest first). */
    readonly announced: BadgeNotice[];
    /** "Shown up to here" as it is now: what Home would keep for the account. */
    readonly mark: bigint | undefined;
    /** Why the app has no badge though it said something: the member that is not the form's. Else undefined. */
    readonly refused: BadgeRefusal | undefined;
    /** Every picture so far, in order. */
    readonly pictures: BadgePicture[];
    /**
     * Resolves when the app has answered what it was asked, or failed to. (A failure is "no badge yet": nothing is
     * shown, and the app's next `badge_changed` is taken as its first value.)
     */
    settled(): Promise<void>;
    /** Home learns of a newer block, of time `seconds`: what the app last said is read again (a notice held back until then is given). */
    newestBlock(seconds: number): void;
    /** THE ACCOUNT CHANGED: the channel runs as `to` now (the account this stand-in was made for, or another). */
    accountChanged(to: string): void;
    /** Home lets go of the channel. */
    stop(): void;
};

/**
 * Home, for ONE app's channel and the account `account`. `mark`: "shown up to here" as an earlier Home left it
 * (none: this device never read the app's badge). `notAfter`: the time of the newest block Home knows.
 */
export const homeStandIn = (channel: Pick<BadgeChannel, "call" | "on">, options: { account: string; notAfter: number; mark?: bigint }): HomeStandIn => {
    let user = options.account;
    let notAfter = options.notAfter;
    let asked: Promise<void> = Promise.resolve();
    const sessions = new Set<() => void>();
    const pictures: BadgePicture[] = [];
    const announced: BadgeNotice[] = [];
    const now = (): BadgePicture => pictures[pictures.length - 1] ?? { count: 0, notices: [], announced: [], mark: options.mark };

    const follower = followBadge(
        {
            call: (method) => {
                const answer = channel.call(method);
                asked = answer.then(
                    () => undefined,
                    () => undefined,
                );
                return answer;
            },
            on: (event, handler) => channel.on(event, handler),
            state: () => ({ user }),
            onSession: (handler) => {
                sessions.add(handler);
                return () => void sessions.delete(handler);
            },
        },
        { account: options.account, mark: options.mark, notAfter: () => notAfter },
        (picture) => {
            pictures.push(picture);
            announced.push(...picture.announced);
        },
    );

    return {
        get count() {
            return now().count;
        },
        get notices() {
            return now().notices;
        },
        announced,
        get mark() {
            return now().mark;
        },
        get refused() {
            return now().refused;
        },
        pictures,
        settled: async () => {
            for (let waited: Promise<void> | undefined; waited !== asked; ) await (waited = asked);
        },
        newestBlock: (seconds) => {
            notAfter = seconds;
            follower.again();
        },
        accountChanged: (to) => {
            user = to;
            [...sessions].forEach((told) => told());
        },
        stop: () => follower.stop(),
    };
};
