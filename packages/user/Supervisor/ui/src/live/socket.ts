// The one socket of this supervisor (one per browser tab) to the node's
// event service, for the home page's feed. See home-page.ts for the whole.
//
// RULES enforced here:
//   - The socket is made here and nowhere else, to the node's `x-events`
//     service; a page cannot open it, name its address or send on it.
//   - It is opened when the feed first needs it (`open`), never before.
//   - The first message signs the socket out (it reads as nobody) and
//     subscribes to the node's block event, which is public; that plain
//     subscription is number 0 and nothing else is ever under 0.
//   - A token is only ever sent in the SAME message as the one query it is
//     for (`query`), and the service of that query is the app the token
//     was issued for: there is no way here to send a token by itself, or a
//     query without one. The node applies `token` before `query`, so no
//     app's query can be read with another app's or user's token.
//   - The token goes to the node and is not kept.
//   - NO CONNECTION IS MADE WITH A TOKEN THE NODE REFUSED ON THIS SOCKET. The
//     node closes a socket whose token it no longer takes with a code of its
//     own (token-ended.ts). Made again with that token it would be closed
//     the same way, round and round: so no timer is set after that close,
//     `on.refused` is told once, and `open` connects nothing for as long as
//     `admission` gives the token that was refused. (The admission token
//     is remembered for this for as long as the socket is held; an app's
//     token never is.) The close does not say WHICH token ended: the
//     admission token, or one that came with a query. Either way the
//     socket rests.
//   - NO SOCKET IS MADE IN THIS FRAME AFTER THE NODE REFUSED ITS PAGE. The
//     node closes a socket with a code of its own (4403, socket-closes.ts)
//     for a message that its rule between two apps' hosts refuses the page
//     that opened the socket. The rule goes by where the socket was opened
//     from, before any token is looked at, and every socket made here is
//     opened from the same place: made again, by this socket or by the one
//     of a feed begun again, it would be closed the same way, on a timer
//     for as long as the tab lives. (No socket made here can meet that close
//     as the node is today: the rule lets the supervisor's pages through.
//     This is the defence for the day one can.) So after that close the
//     page is told `lost`, as at any loss, NO timer is set, nobody is asked
//     for a token (`on.refused` is not told), and for the rest of the
//     frame's life `open` connects nothing and tells `lost`. The number and
//     the node's words go to the console, once, and to no page.
//   - A CONNECTION THE NODE CLOSED BECAUSE THE CHAIN GOES ON FROM ANOTHER
//     BRANCH (1012, socket-closes.ts) IS NO LOSS, if the node had said it
//     is subscribed: `on.switched` is told, the next connection is made in
//     the same turn, no wait grows for it, and the page is told
//     `connecting`, not `lost`. One the node had not said so of takes the
//     wait of a loss, which grows: a node that closes every connection so
//     is not asked round and round.
import { siblingUrl } from "@psibase/common-lib/rpc";

import { fullWaitMs, nodeIsFull } from "../node-full";
import { CLOSE_BETWEEN_HOSTS, branchSwitched, refusedBetweenHosts } from "../socket-closes";
import { tokenEnded } from "../token-ended";
import {
    BLOCK_EVENT_BIT,
    type Codec,
    KIND_UI,
    type SocketMessage,
    type SocketRequest,
} from "./psio";

/** The service whose event announces each block (psibase::blockEventService). */
export const BLOCK_EVENT_SERVICE = "transact";

/**
 * `full`: the node closed the socket for having no place for it
 * (node-full.ts). What it answered stands, nothing more will come, and it
 * is opened again much later than after any other loss.
 */
export type Connection = "connecting" | "open" | "lost" | "full";

/** What an app's plugin asked to be sent (host:home/view `request`). */
export type ViewRequest = {
    target: string;
    body: string;
    mask?: bigint;
    kinds?: number;
};

/** How long to wait before trying something again that failed `n` times. */
export const backoffMs = (n: number) => Math.min(30_000, 1000 * 2 ** n);

export type LiveSocket = ReturnType<typeof createLiveSocket>;

/**
 * THE NODE REFUSED THIS FRAME'S PAGE (the rules above): set at that close
 * and never unset. The FRAME's, not one socket's: a feed that begins again
 * makes a socket of its own, opened from the same place.
 */
let pageRefused = false;

/**
 * `on.state` is told when the socket is being connected, is open (and
 * has asked for blocks) and is lost; `on.message` gets each message. After
 * `lost` or `full`, everything asked of the node on the socket is gone: it
 * connects again by itself, and what was queried is to be queried again
 * once `open`.
 *
 * But one: closed because the node no longer takes the token it said
 * (token-ended.ts), it tells `lost` and then `on.refused`, once, and does
 * NOT connect again by itself; see the rules above.
 *
 * And another: closed because the node refused this frame's page, it tells
 * `lost` and connects NOTHING again, and neither does any socket made in
 * this frame afterwards; see the rules above.
 */
export const createLiveSocket = (
    codec: Codec,
    /** An account's number; 0n if the name is not an account. */
    account: (name: string) => bigint,
    on: {
        state: (state: Connection) => void;
        message: (message: SocketMessage) => void;
        /**
         * The node closed the socket for its token; told after `lost`, once
         * per such close. Nothing connects until `open` is asked while
         * `admission` gives another token.
         */
        refused?: () => void;
        /**
         * The node closed a connection it had said is subscribed because
         * the chain goes on from another branch. Everything asked of the
         * node on it is gone and nothing is wrong: no `lost` is told. The
         * next connection is made as soon as this returns, and what was
         * queried is to be queried again once `open`.
         */
        switched?: () => void;
    },
    /**
     * A token the node admits the socket with, and under which the block
     * event is read: the guest's, or the user's. A node that requires
     * identity closes a socket that asks as nobody. None: asked as nobody,
     * which other nodes answer.
     */
    admission: () => string | undefined = () => undefined,
) => {
    const counters = { queries: 0, bytesSent: 0, bytesReceived: 0 };
    let wanted = false;
    let socket: WebSocket | undefined;
    let ready = false;
    let failures = 0;
    let again: ReturnType<typeof setTimeout> | undefined;
    /** The admission token this connection said ("": it asked as nobody); none: it said nothing yet. */
    let said: string | undefined;
    /** The admission token of the connection the node last closed for its token; none: no such close (or it had said none yet). */
    let refusedToken: string | undefined;
    /** The node said this connection is subscribed (its answer to the first message). */
    let lived = false;

    /** What a connection made now would be admitted with. */
    const admitted = () => admission() ?? "";

    const send = (to: WebSocket, request: SocketRequest) => {
        const packed = codec.pack(request);
        counters.bytesSent += packed.byteLength;
        to.send(packed);
    };

    /** `which` is let go of: nothing it says from here on is heard. */
    const letGo = (which: WebSocket) => {
        socket = undefined;
        ready = false;
        which.onopen = which.onmessage = which.onclose = which.onerror = null;
        which.close();
    };

    /**
     * The socket closed or cannot be understood. `full`: the node closed
     * it for having no place for it, which is no failure and is not
     * counted as one; it is tried again after the wait for that.
     * `refused`: the node closed it for its token; NOTHING is tried again
     * (the rules above).
     */
    const lost = (which: WebSocket, full = false, refused = false) => {
        if (which !== socket) return;
        letGo(which);
        on.state(full ? "full" : "lost");
        if (refused) {
            refusedToken = said;
            on.refused?.();
            return;
        }
        if (wanted)
            again = setTimeout(
                connect,
                full ? fullWaitMs() : backoffMs(failures++),
            );
    };

    /**
     * The node closed the socket for what this frame's page may ask (the
     * rules above): `lost` is told, as at any loss, and NOTHING is tried
     * again, by this socket or by one made in this frame after it.
     * `words`: the node's, for the console alone.
     */
    const rest = (which: WebSocket, words = "") => {
        if (which !== socket) return;
        letGo(which);
        pageRefused = true;
        const close = `${CLOSE_BETWEEN_HOSTS} ${words}`.trim();
        console.warn(
            `Supervisor: live apps: the node closed the socket for what this page may ask (${close}): it is not made again`,
        );
        on.state("lost");
    };

    /**
     * The node closed a connection it had said is subscribed because the
     * chain goes on from another branch (the rules above). No loss and no
     * failure: the holder is told that what was asked on it is gone, and
     * the next connection is made in the same turn.
     */
    const another = (which: WebSocket) => {
        if (which !== socket) return;
        letGo(which);
        on.switched?.();
        connect();
    };

    const connect = () => {
        if (!wanted || socket) return;
        // Not in a frame whose page the node refused: whoever asked is
        // told what a page is told of that.
        if (pageRefused) return on.state("lost");
        // Not with the token the node refused on this socket.
        if (refusedToken !== undefined && admitted() === refusedToken) return;
        const mine = new WebSocket(
            siblingUrl(null, "x-events", "/subscribe").replace(/^http/, "ws"),
        );
        mine.binaryType = "arraybuffer";
        socket = mine;
        said = undefined;
        lived = false;
        on.state("connecting");
        mine.onopen = () => {
            ready = true;
            said = admitted();
            // The admission token and, with it, the block event, under
            // number 0. An app's query brings its own token (below).
            send(mine, {
                token: said,
                subscribe: [
                    {
                        service: account(BLOCK_EVENT_SERVICE),
                        mask: BLOCK_EVENT_BIT,
                        kinds: KIND_UI,
                    },
                ],
            });
            on.state("open");
        };
        mine.onmessage = (event: MessageEvent) => {
            // Nothing on this socket is text.
            if (typeof event.data === "string") return lost(mine);
            counters.bytesReceived += event.data.byteLength;
            let message: SocketMessage;
            try {
                message = codec.unpack(event.data);
            } catch {
                return lost(mine);
            }
            failures = 0;
            if (message.type === "subscribed") lived = true;
            on.message(message);
        };
        // (Each by its number alone: the words that come with it are the
        // node's to change.)
        mine.onclose = (event?: CloseEvent) => {
            if (refusedBetweenHosts(event)) return rest(mine, event?.reason);
            if (branchSwitched(event) && lived) return another(mine);
            lost(mine, nodeIsFull(event), tokenEnded(event));
        };
        mine.onerror = () => lost(mine);
    };

    return {
        counters,

        /** Connects, unless it is connected or connecting. */
        open: () => {
            wanted = true;
            connect();
        },

        /** Closes it for good. Nothing more is told. */
        close: () => {
            wanted = false;
            clearTimeout(again);
            const mine = socket;
            socket = undefined;
            ready = false;
            if (!mine) return;
            mine.onopen = mine.onmessage = mine.onclose = mine.onerror = null;
            mine.close();
        },

        isOpen: () => ready,

        /**
         * Sends `app`'s query as the user `token` was issued to, for `app`,
         * under `sub`: the token and the query in ONE message (see the
         * rules above). The node answers under `sub` and from the block
         * after the answer sends `app`'s events under it. False if the
         * socket is not open: nothing was sent.
         */
        query: (
            app: string,
            token: string,
            sub: number,
            { target, body, mask, kinds }: ViewRequest,
        ): boolean => {
            const service = account(app);
            if (!socket || !ready || !token || !sub || service === 0n)
                return false;
            send(socket, {
                token,
                query: { sub, service, target, body, mask, kinds },
            });
            ++counters.queries;
            return true;
        },

        /** No more of `app`'s events. */
        unsubscribe: (app: string) => {
            if (socket && ready) send(socket, { unsubscribe: [account(app)] });
        },
    };
};
