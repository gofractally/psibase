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
//   - WHETHER IT IS FOLLOWED is said with it (`followed`), and again whenever that is another: Home's OWN host was
//     connected and says it is not any more (`hostState`, judged by host-link.ts as the fuel bar's sign is: a node at
//     its limit, a connection that is lost). No block's time comes by itself then, and no app's event.
//   - A MOMENT (`moment`) is then when the node's head is read, by one ordinary request (`head`), and never otherwise.
// NOTHING HERE RUNS ON A CLOCK, and nothing is asked a second time.
import type { BadgeChannel } from "../../../CommonApi/common/packages/common-lib/src/badge";
import { CHAIN_TIME, CHAIN_TIME_CHANGED, NOT_KNOWN, chainClock } from "./chain-time";
import type { BadgeHooks } from "./hooks";
import { hostLink } from "./host-link";

export type BadgeDoorDeps = {
    /** The dock's own app: the chain's time is asked of its plugin. */
    own: string;
    /** The dock's question of `app`'s client plugin, as that app's own view (carry.ts `ask`). */
    ask(app: string, method: string): Promise<unknown>;
    /** `app`'s plugin said `event` on the dock's channel to it (carry.ts `on`): handed the event's record. Returns the stop. */
    hear(app: string, event: string, tell: (record: unknown) => void): () => void;
    /** The head's time by one ordinary request of the node, in seconds (hooks-live.ts). Rejects where it could not be read. */
    head(): Promise<unknown>;
};

export const badgeDoor = (deps: BadgeDoorDeps) => {
    /** Each app's channel: who the host behind it runs as ("": nobody has been said), and whoever is told when its session is over. */
    const hosts = new Map<string, { user: string; over: Set<() => void> }>();
    const hostOf = (app: string) => {
        let host = hosts.get(app);
        if (!host) hosts.set(app, (host = { user: "", over: new Set() }));
        return host;
    };
    const clock = chainClock({ ask: () => deps.ask(deps.own, CHAIN_TIME), hear: (handler) => deps.hear(deps.own, CHAIN_TIME_CHANGED, handler), head: () => deps.head() });
    /** Whether Home's own host is connected to the network, by its own word (the page's one judgment of it: host-link.ts). */
    const link = hostLink(deps.own);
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
            // (The time as it is known now, and whether a later one comes by itself. Not known: nothing is handed.)
            const hand = () => {
                const now = clock.now();
                if (now !== NOT_KNOWN) onItem({ pending: false, followed: clock.followed(), data: now });
            };
            const stop = clock.subscribe(hand);
            const stopRoad = clock.onRoad(hand);
            watching++;
            clock.want(signedIn);
            hand();
            return () => {
                stop();
                stopRoad();
                watching--;
                clock.want(signedIn && watching > 0);
            };
        },
        moment: () => clock.moment(),
    };

    return {
        ...hooks,
        /**
         * WHAT THE HOST BEHIND THE DOCK'S CHANNEL TO `app` SAYS OF ITSELF (carry.ts `hostRuns`): who it runs as;
         * `another`: it is another session than the one the channel talked to before, and what was asked of that one
         * is ended; `live`: it says it is live. Home's own host is the one the chain's time is asked of.
         */
        hostRuns(app: string, user: string, another: boolean, live: boolean) {
            const host = hostOf(app);
            host.user = user;
            if (another) for (const over of [...host.over]) over();
            if (app === deps.own) clock.hostSaid(live, another);
        },
        /**
         * THE STATE OF THE HOST BEHIND THE DOCK'S CHANNEL TO `app`, as the supervisor says it (carry.ts `hostState`).
         * Home's own host is the one that says whether the chain's time is followed: connected and then not
         * ("lost"), the time is read at a moment from here on; connected again ("back"), it comes by itself.
         */
        hostState(app: string, status: string, session: number | undefined) {
            if (app !== deps.own) return;
            const changed = link.said(app, status, session);
            if (changed) clock.hostLost(changed === "lost");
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
