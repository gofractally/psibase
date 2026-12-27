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
import { siblingUrl } from "@psibase/common-lib/rpc";

import { fullWaitMs, nodeIsFull } from "../node-full";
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
 * `on.state` is told when the socket is being connected, is open (and
 * has asked for blocks) and is lost; `on.message` gets each message. After
 * `lost` or `full`, everything asked of the node on the socket is gone: it
 * connects again by itself, and what was queried is to be queried again
 * once `open`.
 *
 * But one: closed because the node no longer takes the token it said
 * (token-ended.ts), it tells `lost` and then `on.refused`, once, and does
 * NOT connect again by itself; see the rules above.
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

    /** What a connection made now would be admitted with. */
    const admitted = () => admission() ?? "";

    const send = (to: WebSocket, request: SocketRequest) => {
        const packed = codec.pack(request);
        counters.bytesSent += packed.byteLength;
        to.send(packed);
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
        socket = undefined;
        ready = false;
        which.onopen = which.onmessage = which.onclose = which.onerror = null;
        which.close();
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

    const connect = () => {
        if (!wanted || socket) return;
        // Not with the token the node refused on this socket.
        if (refusedToken !== undefined && admitted() === refusedToken) return;
        const mine = new WebSocket(
            siblingUrl(null, "x-events", "/subscribe").replace(/^http/, "ws"),
        );
        mine.binaryType = "arraybuffer";
        socket = mine;
        said = undefined;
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
            on.message(message);
        };
        mine.onclose = (event?: CloseEvent) =>
            lost(mine, nodeIsFull(event), tokenEnded(event));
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
