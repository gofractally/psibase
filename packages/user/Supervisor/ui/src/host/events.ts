// The ONE event socket of a host (the node's service `x-events`): this is
// rust/clpsi/src/events.rs for a browser.
//
// A query sent on the socket is answered at a block and followed by exactly
// the events of its service after that block. Every plugin's subscription
// goes over this one connection, each under a number of its own. Nothing on
// it is JSON: requests and messages are packed (pssz) by live/psio.ts.
//
// When what a subscription delivered can no longer be trusted to be
// complete, the subscription is ENDED with the reason (a kind and a
// sentence), and whoever made it asks again. A plugin may ask again at once:
// the wait before the node is asked again is kept here, for every plugin
// together, and a subscription asked for meanwhile goes with the next
// connection.
//   - the connection dropped (the node closes one that reads too slowly
//     with 1008): connect again, with a growing pause;
//   - the node is at its limit of subscribers (it answers the query, then
//     closes with 1013): the answer stands as a snapshot, the state is "not
//     live", and the next attempt waits 30 to 60 s;
//   - the chain switched forks (`EventsReset`), or the node no longer keeps
//     the blocks since the answer (`EventsGap`): the socket stays.
//
// THE STATE that is told (`SocketState`):
//   "connecting"  a connection is being made, or is made and the node has
//                 not said yet that it is subscribed;
//   "live"        THE NODE SAID THIS SOCKET IS SUBSCRIBED (`EventsSubscribed`,
//                 its answer to the block's subscription, which every
//                 connection asks first): events follow. An answer to a
//                 query does not say so: a node at its limit answers too,
//                 and then closes. A connection on which no query was
//                 asked (the head alone) is live the same way: the block's
//                 subscription is one, and a socket the node subscribed
//                 stays subscribed for the queries asked on it later;
//   "stale"       the connection dropped: it is made again after the pause;
//   "not live"    the node closed it for having no place (1013).
import { failure } from "./failure";
import { BLOCK_EVENT_BIT, type Codec, KIND_UI } from "./codec";

export type SocketState =
    | { status: "connecting" }
    | { status: "live" }
    | { status: "stale"; reason: string }
    | { status: "not live"; reason: string };

export { failure } from "./failure";

export interface SocketLike {
    binaryType: string;
    onopen: ((event: unknown) => void) | null;
    onmessage: ((event: { data: unknown }) => void) | null;
    onclose: ((event: { code?: number; reason?: string }) => void) | null;
    onerror: ((event: unknown) => void) | null;
    send(data: Uint8Array): void;
    close(): void;
}

export type EventSocketDeps = {
    codec: Codec;
    /** An account's number; 0n if the name is not an account. */
    accountNumber: (name: string) => bigint;
    /** A new connection to the node's event service. */
    connect: () => SocketLike;
    /** The user's token as it is now; none: the socket reads as nobody. */
    token(): string | undefined;
    setTimeout: (run: () => void, ms: number) => unknown;
    random?: () => number;
};

export type EventSocketHandlers = {
    state(state: SocketState): void;
    /** The chain's head moved to `block`. */
    head(block: number): void;
    answer(sub: number, block: number, status: number, body: Uint8Array): void;
    events(sub: number, block: number, bodies: Uint8Array[]): void;
    /** The subscription is over; `reason` is a failure with a kind. */
    ended(sub: number, reason: string): void;
    /** The node's reset notice (the chain switched forks), told once, before the subscriptions are ended for it. */
    reset?(): void;
};

/** Where a query that is not GraphQL text is POSTed on the service's host, and as what (door.ts). */
export type QueryDoor = { target: string; contentType: string };
type Wanted = { service: string; query: string | Uint8Array; door?: QueryDoor; sent: boolean };

const BLOCK_SUB = 0;
/** How long a connection opened ahead (`prepare`) is kept for a subscription that has not come. */
export const PREPARED_MS = 10_000;
const TRANSACT = "transact";

export const createEventSocket = (deps: EventSocketDeps, on: EventSocketHandlers) => {
    const wanted = new Map<number, Wanted>();
    const transact = deps.accountNumber(TRANSACT);
    let socket: SocketLike | undefined;
    let open = false;
    let live = false;
    let failures = 0;
    let stopped = false;
    let started = false;

    const sendQuery = (sub: number, want: Wanted) => {
        socket!.send(
            deps.codec.pack({
                query: want.door
                    ? { sub, service: deps.accountNumber(want.service), target: want.door.target, body: want.query, contentType: want.door.contentType }
                    : { sub, service: deps.accountNumber(want.service), target: "/graphql", body: want.query },
            }),
        );
        want.sent = true;
    };

    // Every subscription ends with `reason`. The list is emptied BEFORE anybody is told: whoever is told
    // may ask again in the same turn (a plugin may ask again at once), and what it asks then is of the
    // next connection, not of the list being ended.
    const endAll = (reason: string) => {
        const ending = [...wanted.keys()];
        wanted.clear();
        for (const sub of ending) on.ended(sub, reason);
    };

    const lost = (reason: string, notLive: boolean) => {
        if (stopped) return;
        socket = undefined;
        open = false;
        live = false;
        endAll(reason);
        // (The node's close for having no place is no failure of the connection: it does not lengthen the pause after a drop.)
        if (!notLive) failures += 1;
        const random = (deps.random ?? Math.random)();
        const pause = notLive
            ? 30_000 + Math.floor(random * 30_000)
            : Math.min(10_000, 500 * 2 ** Math.min(failures, 5));
        on.state(notLive ? { status: "not live", reason } : { status: "stale", reason });
        deps.setTimeout(connect, pause);
    };

    const received = (data: ArrayBuffer) => {
        let message;
        try {
            message = deps.codec.unpack(data);
        } catch {
            return; // none of the known messages
        }
        switch (message.type) {
            case "subscribed":
                // THE NODE'S WORD THAT THIS SOCKET IS SUBSCRIBED: its answer to the block's subscription, which is
                // the first thing asked on every connection (`opened`). Only now is the state "live". A socket the
                // node has no place for is told nothing of the kind: its queries are answered (`result`, below) and
                // it is closed with 1013, so an answer says nothing of whether events will follow.
                if (!live) {
                    live = true;
                    failures = 0;
                    on.state({ status: "live" });
                }
                return;
            case "result":
                if (wanted.has(message.sub)) on.answer(message.sub, message.block, message.status, message.body);
                return;
            case "events":
                if (message.sub === BLOCK_SUB) {
                    for (const body of message.bodies) {
                        const head = deps.codec.blockEvent(body, transact);
                        if (head) on.head(head.block);
                    }
                } else if (wanted.has(message.sub)) on.events(message.sub, message.block, message.bodies);
                return;
            case "reset":
                on.reset?.();
                for (const sub of [...wanted.keys()]) on.ended(sub, failure("reset", "the chain switched forks"));
                wanted.clear();
                return;
            case "gap":
                if (wanted.delete(message.sub))
                    on.ended(message.sub, failure("reset", "the node no longer keeps the blocks since the answer"));
                return;
        }
    };

    // A connection opened AHEAD of the first subscription (`prepare`): it
    // says nothing to the node and nothing to anybody here until `connect`
    // takes it. One that failed, closed or was not taken in time is dropped
    // without a word: `connect` then makes its own, and says why if it fails.
    let prepared: { socket: SocketLike; open: boolean } | undefined;
    const drop = (which: SocketLike) => {
        if (prepared?.socket !== which) return false;
        prepared = undefined;
        return true;
    };

    function connect() {
        if (stopped) return;
        on.state({ status: "connecting" });
        const ready = prepared;
        prepared = undefined;
        let mine: SocketLike;
        try {
            mine = ready?.socket ?? deps.connect();
        } catch (e) {
            return lost(failure("lost", String((e as Error)?.message ?? e)), false);
        }
        socket = mine;
        mine.binaryType = "arraybuffer";
        const opened = () => {
            if (socket !== mine) return;
            open = true;
            // Who everything after is read as, and the node's block event.
            mine.send(
                deps.codec.pack({
                    token: deps.token() ?? "",
                    subscribe: [{ service: transact, mask: BLOCK_EVENT_BIT, kinds: KIND_UI }],
                }),
            );
            for (const [sub, want] of wanted) sendQuery(sub, want);
        };
        mine.onopen = opened;
        mine.onmessage = (event) => {
            if (socket === mine && event.data instanceof ArrayBuffer) received(event.data);
        };
        mine.onerror = () => undefined; // a close follows
        mine.onclose = (event) => {
            if (socket !== mine) return;
            const text = event?.reason ?? "";
            switch (event?.code) {
                case 1013:
                    return lost(failure("no-place", `the node is busy (${text}): what is shown is not live`), true);
                case 1008:
                    return lost(failure("too-slow", `the node closed the connection (${text})`), false);
                default:
                    return lost(failure("lost", `the connection dropped (${event?.code ?? "?"} ${text})`.trim()), false);
            }
        };
        // Taken already open: what `onopen` would have sent is sent now.
        if (ready?.open) opened();
    }

    return {
        /**
         * `query` of `service`, then its events: GraphQL text for its `/graphql`, or (with `door`) a body
         * for another of its doors (a pql request for `/pql`). Replaces the service's earlier one.
         */
        subscribe(sub: number, service: string, query: string | Uint8Array, door?: QueryDoor) {
            for (const [old, want] of [...wanted])
                if (want.service === service) {
                    wanted.delete(old);
                    on.ended(old, failure("host", "replaced by a newer subscription"));
                }
            const want: Wanted = { service, query, ...(door ? { door } : {}), sent: false };
            wanted.set(sub, want);
            if (!started) {
                started = true;
                connect();
            } else if (open) sendQuery(sub, want);
        },
        unsubscribe(sub: number) {
            const want = wanted.get(sub);
            if (!want) return;
            wanted.delete(sub);
            if (open && want.sent) socket!.send(deps.codec.pack({ unsubscribe: [deps.accountNumber(want.service)] }));
        },
        /** Opens the socket for the head alone, if nothing has yet. */
        start() {
            if (!started) {
                started = true;
                connect();
            }
        },
        /**
         * Opens the connection before anything is subscribed, so that the
         * first subscription does not wait for it: a plugin's files are
         * fetched meanwhile. Nothing is sent on it (not the token either) and
         * no state is told until a subscription, or `start`, takes it; if
         * none does within PREPARED_MS it is closed.
         */
        prepare() {
            if (started || stopped || prepared) return;
            let ahead: SocketLike;
            try {
                ahead = deps.connect();
            } catch {
                return; // `connect` will say why, if it still fails then
            }
            const mine = { socket: ahead, open: false };
            prepared = mine;
            ahead.binaryType = "arraybuffer";
            ahead.onopen = () => void (mine.open = true);
            ahead.onmessage = null;
            ahead.onerror = () => undefined; // a close follows
            ahead.onclose = () => void drop(ahead);
            deps.setTimeout(() => {
                if (!drop(ahead)) return;
                ahead.onclose = null;
                try {
                    ahead.close();
                } catch {
                    /* already gone */
                }
            }, PREPARED_MS);
        },
        /**
         * The token was replaced: the connection that was told the old one is closed and another is
         * made AT ONCE, which says the new one. What was subscribed ends as lost (it was read as the
         * old token's user) and is asked for again by whoever made it; that goes with the new
         * connection. THIS IS NOT A FAILURE: nothing dropped, so there is no pause before the new
         * connection, the count of failures (which lengthens the pause after a real one) is as it
         * was, and the state told is "connecting", not "stale": no page is told that something was
         * lost. A connection that has not said who it is yet (not open, or none before the next
         * attempt) is left alone: it reads the token when it opens.
         */
        reconnect(why: string) {
            const mine = socket;
            if (!mine || !open || stopped) return;
            mine.onclose = null;
            try {
                mine.close();
            } catch {
                /* already gone */
            }
            socket = undefined;
            open = false;
            live = false;
            endAll(failure("lost", why));
            connect();
        },
        stop() {
            stopped = true;
            const ahead = prepared?.socket;
            prepared = undefined;
            try {
                ahead?.close();
            } catch {
                /* already gone */
            }
            const mine = socket;
            socket = undefined;
            try {
                mine?.close();
            } catch {
                /* already gone */
            }
        },
    };
};

export type EventSocket = ReturnType<typeof createEventSocket>;
