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
// when the node is asked again is kept here, for every plugin together, and
// a subscription asked for meanwhile goes with the next connection.
//   - the connection dropped (the node closes one that reads too slowly
//     with 1008): connect again, with a growing pause;
//   - the node is at its limit of subscribers (it answers the query, then
//     closes with 1013): the answer stands as a snapshot, the state is "not
//     live", and NOTHING IS SCHEDULED: see below;
//   - the chain switched forks (`EventsReset`), or the node no longer keeps
//     the blocks since the answer (`EventsGap`): the socket stays.
//
// A NODE THAT HAS NO PLACE IS NOT ASKED AGAIN BECAUSE TIME PASSED. It said
// it is full; a connection made on a timer would be a poll of it, with every
// subscription asked once more each time. It is asked again, on a new
// connection and with everything subscribed to, so that what the person
// looks at is read again then (a refresh on action or navigation in place
// of live updates), at these and at nothing else:
//   - AT ONCE, for what has nothing to show yet: a page connected
//     (`moment(true)`: whoever holds this socket says so), or a query is
//     subscribed to that is not one of those the node's close ended
//     (`subscribe`). A view a person opens is not left empty.
//   - AT A PERSON'S MOMENT (`moment()`: a page called, or its window came
//     to the front), for what would only ask again what that close ended:
//     not sooner than `NO_PLACE_FLOOR_MS` after the node last said so. That
//     floor is a BOUND on what such moments cause, not a wait that ends in
//     anything: a moment inside it is dropped, and when it is over nothing
//     happens until the next moment.
//   - NEVER for a subscription that asks again what that close ended (a
//     plugin subscribes again at once when its subscription ends, answered
//     or not): that is held for the next connection. So a node that closes
//     at once is not asked at once, round and round.
// One attempt is under way at a time; what is asked meanwhile goes on it.
//
// THE TIMERS THAT REMAIN, and why neither is a poll:
//   - after a DROPPED connection (any close but 1013, or one that could not
//     be made): the next one, after a pause that grows to 10 s. A connection
//     that was lost is being made again; nothing is asked of a node that
//     said no.
//   - for a connection opened ahead (`prepare`): it is closed if nothing
//     took it within `PREPARED_MS`. It runs once and asks nothing.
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
//   "not live"    the node closed it for having no place (1013). It stays
//                 so, through every attempt a moment makes, until the node
//                 says a connection is subscribed ("live") or one drops
//                 ("stale"): an attempt is not a change of state, and
//                 nobody is told of one ("connecting" is not said, and "not
//                 live" is not said again for the same reason).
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
    /** The host's clock, in ms. Read at a moment, to hold the floor (`NO_PLACE_FLOOR_MS`); nothing is scheduled by it. */
    now(): number;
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
/** Whether two subscriptions ask the node the same thing: the same door, and the same text or the same bytes. */
const sameQuery = (a: Wanted, b: Wanted): boolean => {
    if (a.door?.target !== b.door?.target || a.door?.contentType !== b.door?.contentType) return false;
    const [x, y] = [a.query, b.query];
    if (typeof x === "string" || typeof y === "string") return x === y;
    return x.length === y.length && x.every((byte, i) => byte === y[i]);
};

const BLOCK_SUB = 0;
/** How long a connection opened ahead (`prepare`) is kept for a subscription that has not come. */
export const PREPARED_MS = 10_000;
/**
 * The least time between the node's close for having no place (1013) and a connection that a person's moment
 * makes (`moment`). A bound, not a timer: nothing is scheduled for it, and nothing happens when it is over.
 */
export const NO_PLACE_FLOOR_MS = 30_000;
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
    /**
     * THE NODE'S LAST WORD WAS THAT IT HAS NO PLACE (1013): when it said so, by the host's clock, and the reason
     * that was told. Set from that close until a connection is subscribed or drops; while it is set the state is
     * "not live", no connection is scheduled, and the next one is made at a moment (`moment`) or for a query
     * that close did not end (`subscribe`).
     */
    let noPlace: { at: number; reason: string } | undefined;
    /**
     * WHAT THE NODE'S LAST CLOSE FOR HAVING NO PLACE ENDED, by service: the subscriptions there were at that close
     * (one a service). Made anew at each such close, and read only while `noPlace` is set. A subscription that asks
     * one of these again is what a plugin does at once when its subscription ends: it is HELD for the next
     * connection (it was answered, and the answer stands as a snapshot; or the node closed before it answered, and
     * would again). One for anything else has nothing to show yet, and is asked at once (`subscribe`).
     */
    let refused = new Map<string, Wanted>();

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
        if (notLive) {
            // THE NODE HAS NO PLACE. Nothing is scheduled: the next connection is a moment's, or a new query's (see
            // the top). It is no failure of the connection either: it does not lengthen the pause after a drop. And
            // a state is told when it changes: an attempt that ended as the one before tells nobody anything.
            // (Noted BEFORE the subscriptions are ended: whoever is told may subscribe again in the same turn.)
            const told = noPlace?.reason === reason;
            noPlace = { at: deps.now(), reason };
            refused = new Map([...wanted.values()].map((want) => [want.service, want]));
            endAll(reason);
            if (!told) on.state({ status: "not live", reason });
            return;
        }
        // A LOST CONNECTION is made again, after a pause that grows: that is no poll of a node that said no.
        noPlace = undefined;
        endAll(reason);
        failures += 1;
        on.state({ status: "stale", reason });
        deps.setTimeout(connect, Math.min(10_000, 500 * 2 ** Math.min(failures, 5)));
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
                    noPlace = undefined;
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
        // (An attempt at a node that said it has no place is no change of state: "not live" until it is subscribed or drops.)
        if (!noPlace) on.state({ status: "connecting" });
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
            // THE NODE SAID IT HAS NO PLACE, and this is not one of the queries its close ended: whoever asks has
            // nothing to show for it. Asked at once, whatever the floor. (One that close ended is held: see the top.)
            else if (noPlace && !socket) {
                const before = refused.get(service);
                if (!before || !sameQuery(before, want)) connect();
            }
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
            // (Whoever was told may have asked something new in the same turn, which at a node with no place connects by itself.)
            if (!socket) connect();
        },
        /**
         * A PERSON'S MOMENT, said by whoever holds this socket (host.ts). Where the node's last word was that it
         * has no place, it is asked again NOW, on a new connection, with everything that is subscribed to; never
         * while an attempt is under way. `page`: a page connected, and has nothing to show yet: at once. Otherwise
         * (a page called its plugin, opened a live query on it, or came to the front) it would only ask again what
         * the node's close ended: not within `NO_PLACE_FLOOR_MS` of that word. Nothing is scheduled: a moment inside the floor
         * is dropped. Anywhere else (never connected, connecting, live, a drop's retry waiting) a moment does
         * nothing. (A clock that was set back does not hold the floor: the moment connects.)
         */
        moment(page = false) {
            if (!noPlace || socket) return;
            const since = deps.now() - noPlace.at;
            if (!page && since >= 0 && since < NO_PLACE_FLOOR_MS) return;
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
