// HOME · THE WAY TO THE APPS' BADGES, LIVE (hooks.ts `BadgeHooks`): each app's badge channel, and the chain's time.
//
// AN APP'S CHANNEL (`badgeChannel`) is the dock's own channel to that app's client plugin, on which the dock is that
// app's own view (carry.ts `ask`, `on`: `dock/<app>`): `badge` is asked and `badge_changed` heard there, as the app's
// own page would, for whatever app the person added. No app is named here.
//   - WHO IT RUNS AS is the word of the host behind that channel (`hostRuns`), never the page's own belief: until that
//     host has said somebody, it runs as nobody, and whatever comes on it is dropped by the follower (common-lib
//     badge.ts `followBadge`).
//   - ITS SESSION IS OVER when that host is another session than the one the channel talked to (its plugin was
//     started again): whoever follows is told (`onSession`), AFTER the carrier ended what was asked of the session
//     before, so that the one question asked because of it is asked of the new session.
//   - ANOTHER ACCOUNT (`began`): the carrier closed its channels. Every channel runs as nobody until its next host
//     says who it runs as.
// THE CHAIN'S TIME (`chainTime`) is what Home's own plugin says (chain-time.ts): handed when it is known and at each
// later one. Until then nothing is handed, and Home follows no app (badges.ts).
// NOTHING HERE RUNS ON A CLOCK, and nothing is asked a second time.
import type { BadgeChannel } from "../../../CommonApi/common/packages/common-lib/src/badge";
import { CHAIN_TIME, CHAIN_TIME_CHANGED, NOT_KNOWN, chainClock } from "./chain-time";
import type { BadgeHooks } from "./hooks";

export type BadgeDoorDeps = {
    /** The dock's own app: the chain's time is asked of its plugin. */
    own: string;
    /** The dock's question of `app`'s client plugin, as that app's own view (carry.ts `ask`). */
    ask(app: string, method: string): Promise<unknown>;
    /** `app`'s plugin said `event` on the dock's channel to it (carry.ts `on`): handed the event's record. Returns the stop. */
    hear(app: string, event: string, tell: (record: unknown) => void): () => void;
};

export const badgeDoor = (deps: BadgeDoorDeps) => {
    /** Each app's channel: who the host behind it runs as ("": nobody has been said), and whoever is told when its session is over. */
    const hosts = new Map<string, { user: string; over: Set<() => void> }>();
    const hostOf = (app: string) => {
        let host = hosts.get(app);
        if (!host) hosts.set(app, (host = { user: "", over: new Set() }));
        return host;
    };
    const clock = chainClock({ ask: () => deps.ask(deps.own, CHAIN_TIME), hear: (handler) => deps.hear(deps.own, CHAIN_TIME_CHANGED, handler) });
    /** Whether somebody is signed in, and how many follow the chain's time. */
    let signedIn = false;
    let watching = 0;

    const hooks: BadgeHooks = {
        badgeChannel: (app): BadgeChannel => ({
            call: (method) => deps.ask(app, method),
            on: (event, handler) => deps.hear(app, event, handler),
            state: () => ({ user: hostOf(app).user }),
            onSession: (handler) => {
                const { over } = hostOf(app);
                over.add(handler);
                return () => void over.delete(handler);
            },
        }),
        chainTime: (onItem) => {
            const hand = (time: number) => onItem({ pending: false, followed: true, data: time });
            const stop = clock.subscribe(hand);
            watching++;
            clock.want(signedIn);
            const now = clock.now();
            if (now !== NOT_KNOWN) hand(now);
            return () => {
                stop();
                watching--;
                clock.want(signedIn && watching > 0);
            };
        },
    };

    return {
        ...hooks,
        /** A host said its state on the dock's channel to `app`'s plugin (carry.ts `hostState`): Home's own is the one the chain's time is asked of. */
        hostSaid(app: string, status: string, session?: number) {
            if (app === deps.own) clock.hostSaid(status, session);
        },
        /**
         * WHO THE HOST BEHIND THE DOCK'S CHANNEL TO `app` RUNS AS (carry.ts `hostRuns`). `another`: it is another
         * session than the one the channel talked to before, and what was asked of that one is ended.
         */
        hostRuns(app: string, user: string, another: boolean) {
            const host = hostOf(app);
            host.user = user;
            if (another) for (const over of [...host.over]) over();
        },
        /** WHO IS SIGNED IN NOW (null: nobody): the channels of the account before are closed, and none runs as anybody until its host says so. */
        began(who: string | null) {
            for (const host of hosts.values()) host.user = "";
            clock.forget();
            signedIn = who !== null;
            clock.want(signedIn && watching > 0);
        },
    };
};
export type BadgeDoor = ReturnType<typeof badgeDoor>;
