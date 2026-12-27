// What a page asks of the supervisor about installed apps, and what it is
// told. See home-page.ts for the whole.
//
// RULES enforced here:
//   - Who is asking is the ORIGIN of the page that sent the request, as
//     the browser reports it; nothing in a request says who is asking. A
//     page that is no app of this network is refused at once.
//   - Everything but asking for access goes through `granted` (grants.ts):
//     a page whose app is not on the user's list is told `not-granted`,
//     never prompted from here.
//   - Everything is posted to the parent window with that page's origin
//     as the target, never "*".
//   - The page is sent `LiveAppsPayload` and nothing else: names of apps,
//     each app's state and card, notices and counters. No token, no
//     query, no answer and no event is in any of it (the token never
//     reaches this file).
//   - The page is told once per block, when the node's block event has had
//     its turn behind that block's plugin calls, and at once on a change
//     that has no block.
import {
    type LiveAppsPayload,
    type LiveFeed,
    buildLiveAppsMessage,
    isLiveAppsRequest,
} from "@psibase/common-lib/messaging";

import { type CallHandler, addCallHandler } from "../window-messaging";
import { type LiveApps, createLiveApps } from "./apps";
import {
    NotGranted,
    granted,
    listAccess,
    requestAccess,
    revokeAccess,
} from "./grants";
import { type AsPage, NeedsUser, appOfOrigin } from "./home-page";
import { installApp, installedApps, removeApp } from "./installed";
import { liveCodec } from "./psio";
import { type LiveSocket, createLiveSocket } from "./socket";

/** A request of a page, and so where its answers go. */
type Asked = { id: string; origin: string };

/** The page's subscription: one at a time, since there is one page. */
type Feed = Asked & {
    connection: LiveFeed["connection"];
    /**
     * The node closed a socket for having no place for it, and has taken
     * none as a subscriber since. Until it does, the page is told `full`
     * whatever the socket is doing: it is opened and asked again from
     * time to time, and what is shown is as of the last answers.
     */
    full?: boolean;
    /** Who the apps are shown for; none: nobody is signed in. */
    user?: string;
    socket?: LiveSocket;
    apps?: LiveApps;
};

let feed: Feed | undefined;

const post = (to: Asked, payload: LiveAppsPayload) =>
    window.parent.postMessage(buildLiveAppsMessage(to.id, payload), to.origin);

/** Tells the page everything; with `at`, as of the end of that block. */
const tell = (mine: Feed, at?: { block: number; time: number }) => {
    if (feed !== mine) return;
    const { queries = 0, bytesSent = 0, bytesReceived = 0 } =
        mine.socket?.counters ?? {};
    post(mine, {
        kind: "feed",
        feed: {
            connection: mine.connection,
            signedIn: mine.user !== undefined,
            // The account's name, and nothing else about it.
            ...(mine.user !== undefined && { user: mine.user }),
            ...at,
            apps: mine.apps?.list() ?? [],
            // Notices go with a block, whose time they are given.
            notices: (at && mine.apps?.takeNotices(at)) || [],
            counters: {
                queries,
                bytesSent,
                bytesReceived,
                ...(mine.apps?.counters() ?? { events: 0, blocks: 0, plugins: [] }),
            },
        },
    });
};

const end = () => {
    const ended = feed;
    feed = undefined;
    ended?.apps?.stop();
    ended?.socket?.close();
};

/** The request failed or was refused: the page is told which. */
const failed = (to: Asked) => (e: unknown) => {
    if (feed?.id === to.id) end();
    if (e instanceof NotGranted) return post(to, { kind: "not-granted" });
    if (e instanceof NeedsUser) return post(to, { kind: "prompt" });
    post(to, { kind: "error", message: e instanceof Error ? e.message : String(e) });
};

/** ONE turn: who is signed in, and what the node admits the socket with. */
const readTurn = (to: Asked, asGranted: AsPage) =>
    asGranted(to.origin, undefined, (turn) => ({
        user: turn.user,
        userKeys: turn.userKeys,
        admission: turn.admission(),
    }));

/**
 * Starts the feed for the page: who is signed in, their apps, the socket.
 * `asGranted` refuses every turn of it, from the first, unless the page's
 * app is on the user's list. `read`: what a turn already read for it (it
 * makes none of its own for that).
 */
const begin = async (
    to: Asked,
    asGranted: AsPage,
    read?: Awaited<ReturnType<typeof readTurn>>,
) => {
    end();
    const mine: Feed = { ...to, connection: "idle" };
    feed = mine;
    const { user, userKeys, admission } = read ?? (await readTurn(to, asGranted));
    // Nobody is signed in: there is nothing to show and nothing to connect.
    if (!user) return tell(mine);
    // Loaded only when a feed is asked for: psio, and the code that
    // has the account numbers.
    const [codec, { accountNumber }] = await Promise.all([
        liveCodec(),
        import("../../../../CommonApi/common/packages/common-lib/src/account-number"),
    ]);
    // Stopped, or asked again, in the meantime.
    if (feed !== mine) return;
    mine.user = user;
    const socket = createLiveSocket(codec, accountNumber, {
        state: (state) => {
            if (state === "full") mine.full = true;
            mine.connection = mine.full ? "full" : state;
            if (state === "lost") apps.disconnected();
            if (state === "full") apps.paused();
            tell(mine);
            if (state === "open") apps.connected();
        },
        message: (message) => {
            // The answer to the plain subscription to blocks, which a node
            // with no place for the socket does not give: this one is
            // being sent events.
            if (message.type === "subscribed" && mine.full) {
                mine.full = false;
                mine.connection = "open";
                tell(mine);
            }
            apps.receive(message);
        },
        // The node closed the socket because it no longer takes a token it
        // said (socket.ts): the page was told `lost`, and the socket does
        // not connect again. ONE new turn reads what a socket would be
        // admitted with NOW. Another token (the person signed in again
        // meanwhile): the feed begins again with it, from that turn. The
        // same, or none: nothing is begun, and the feed stays `lost` with
        // no socket: NO CONNECTION IS MADE WITH THE TOKEN THE NODE REFUSED.
        // That turn failing changes nothing either. The page is told
        // nothing new by any of it.
        refused: () =>
            void readTurn(to, asGranted).then(
                (now) => {
                    if (feed !== mine) return;
                    if (now.admission === undefined || now.admission === admission) return;
                    void begin(to, asGranted, now).catch(failed(to));
                },
                () => undefined,
            ),
        // The node closed the socket because the chain goes on from another
        // branch (socket.ts): every subscription is gone and nothing is
        // wrong with any app or with the connection. What an app showed
        // stays shown, nothing is counted against it, and it is asked anew
        // when the next connection, which is being made already, is open.
        switched: () => apps.paused(),
    }, () => admission);
    const apps = createLiveApps({
        asPage: asGranted,
        pageOrigin: to.origin,
        user,
        userKeys,
        socket,
        codec,
        account: accountNumber,
        changed: (at) => tell(mine, at),
        // Somebody else signed in at the page, or its access was taken
        // away: start over, which finds out which.
        startOver: () => {
            if (feed === mine) void begin(to, asGranted).catch(failed(to));
        },
    });
    Object.assign(mine, { socket, apps });
    for (const app of installedApps(user)) apps.add(app);
    // Only now, and only because the page asked for the feed.
    socket.open();
};

/** Takes the page's requests. */
export const registerLiveApps = (handlers: CallHandler[], asPage: AsPage) => {
    const asGranted = granted(asPage);
    addCallHandler(handlers, isLiveAppsRequest, async (msg) => {
        const request = msg.data;
        // `msg.origin` is the browser's word for where the message came
        // from. The request's own fields are `id`, `action` and `app`.
        const to: Asked = { id: request.id, origin: msg.origin };
        try {
            if (!(await appOfOrigin(msg.origin)))
                throw new Error("Not an app of this network");
            switch (request.action) {
                case "stop":
                    // Its own feed, by the number it chose.
                    if (feed?.id === request.id && feed?.origin === msg.origin) end();
                    return;
                case "subscribe":
                    return await begin(to, asGranted);
                case "access":
                    // The one request a page that has no access may make.
                    await requestAccess(asPage, msg.origin);
                    return post(to, { kind: "access" });
                case "granted":
                    return post(to, {
                        kind: "granted",
                        apps: await asGranted(msg.origin, undefined, listAccess),
                    });
                case "revoke": {
                    const { app } = request;
                    const apps = await asGranted(msg.origin, undefined, (turn) =>
                        revokeAccess(turn, app),
                    );
                    return post(to, { kind: "granted", apps });
                }
            }
            const { action } = request;
            const user = await asGranted(msg.origin, undefined, (turn) => turn.user);
            if (!user) throw new Error("Nobody is signed in");
            const apps =
                action === "install"
                    ? installApp(user, request.app)
                    : action === "remove"
                      ? removeApp(user, request.app)
                      : installedApps(user);
            post(to, { kind: "apps", apps });
            // The feed follows the list, if it is this user's.
            if (feed?.user !== user) return;
            if (action === "install") feed.apps?.add(request.app);
            if (action === "remove") feed.apps?.remove(request.app);
            if (action === "retry") feed.apps?.retry(request.app);
        } catch (e) {
            failed(to)(e);
        }
    });
};
