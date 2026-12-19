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
// THE HOST'S OWN LISTENERS (`register`) travel on the same connection: events
// of a service that the host itself listens to, whether or not a plugin
// subscribed to it. The reader of the node's block event is the first of
// them, and one like any other.
//
// THE NODE KEEPS ONE FILTER FOR A SERVICE ON A SOCKET
// (packages/local/XEvents/src/XEvents.cpp: a `subscribe` erases the socket's
// filter for the service and adds the new one, lines 182-183; a `query` does
// the same, 231-232; an `unsubscribe` removes it whoever asked, 169). So:
//   - WHAT IS SENT FOR A SERVICE IS ONE FILTER: the bits and the kinds of
//     every listener of it, OR-ed (`merged`). Never one listener's alone:
//     that would end every other's.
//   - That one filter matches more than any listener asked for (an event of
//     one's kind with another's bit). AN EVENT IS HANDED TO A LISTENER ONLY
//     IF ITS KIND BIT AND ITS EVENT BIT ARE BOTH THE LISTENER'S (`hand`): no
//     listener sees another's events.
//   - A PLUGIN'S SUBSCRIPTION to such a service is a `query`, sent with no
//     mask and no kinds, which the node reads as every event of the service
//     of every kind: that contains every listener's, and it IS the service's
//     one filter while the subscription lasts. The listeners' events then
//     arrive under the plugin's number and are handed out from there; a
//     listener registered meanwhile needs nothing sent; and when the
//     subscription is over the merged filter is put back in its place
//     instead of the service being unsubscribed.
import { failure } from "./failure";
import { BLOCK_EVENT_BIT, type Codec, KIND_UI, eventOf } from "./codec";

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

/**
 * A LISTENER OF THE HOST'S OWN (`register`): the events of ONE service that are of one of `kinds` and one of
 * `bits`. (For a GUEST none is to be registered: a node that asks who is asking tells a guest of blocks only. It
 * closes the socket of a guest that asks for another service's events, and narrows a filter for `transact` to the
 * block event: packages/local/XEvents/src/XEvents.cpp `mayRead`.)
 */
export type Listener = {
    service: string;
    /** Which of the service's events: the event bit of each (psibase/UiEvent.hpp, the low 56 bits of an event's type), OR-ed. */
    bits: bigint;
    /** Of which kinds: the bit of each (codec.ts `KIND_UI`, `KIND_HISTORY`), OR-ed. */
    kinds: number;
    /**
     * One event of `block` whose kind bit and whose event bit are both among those, as its bytes. No other event
     * is handed here. THE SAME EVENT MAY BE HANDED TWICE: when the service's one filter changes hands within a
     * block (a plugin's subscription takes its place, or ends), the node gives the filter that is new under its
     * number what was already sent of the block being delivered (rust/node/psinode-native/src/ui_events.rs
     * `replay_open`). A listener takes an event it has had without harm.
     */
    event(block: number, body: Uint8Array): void;
    /**
     * WHETHER ITS EVENTS ARE HEARD. A block: its filter is in effect on this connection, and its events of every
     * block AFTER that one follow; what there was at or before it, since it was last heard, was not heard.
     * `undefined`: not heard now (the connection is gone, or the node stopped sending for its service), until a
     * block is said again. A block is said to a listener that was registered BEFORE a connection's first request
     * (the node's first answer on a connection is the answer to that request); one registered on an open
     * connection is sent its events from then on and is told no block before the next connection.
     */
    heard?(block: number | undefined): void;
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
    /**
     * The listeners, in the order they were registered. `awaited`: it was in this connection's first request, and
     * the node has not answered that yet. `hearing`: it was last told a block.
     */
    type Held = { listener: Listener; number: bigint; awaited: boolean; hearing: boolean };
    const listeners: Held[] = [];
    const listen = (listener: Listener) => void listeners.push({ listener, number: deps.accountNumber(listener.service), awaited: false, hearing: false });
    // The node's block event: the chain's head moved.
    listen({
        service: TRANSACT,
        bits: BLOCK_EVENT_BIT,
        kinds: KIND_UI,
        event: (_block, body) => {
            const head = deps.codec.blockEvent(body, transact);
            if (head) on.head(head.block);
        },
    });
    /** THE ONE FILTER that is sent for `service`: the bits and the kinds of every listener of it, OR-ed. None: nobody listens to it. */
    const merged = (service: string) => {
        const of = listeners.filter((each) => each.listener.service === service);
        if (of.length === 0) return undefined;
        return { service: of[0].number, mask: of.reduce((all, each) => all | each.listener.bits, 0n), kinds: of.reduce((all, each) => all | each.listener.kinds, 0) };
    };
    /**
     * AN EVENT IS HANDED to each listener whose service it is of, whose kinds its kind bit is among and whose bits
     * its event bit is among: to no other. (Whose an event is and of which type is the NODE's word.)
     */
    const hand = (block: number, body: Uint8Array) => {
        const event = eventOf(body);
        if (!event) return;
        for (const each of [...listeners])
            if (each.number === event.service && (each.listener.kinds & event.kinds) !== 0 && (each.listener.bits & event.event) !== 0n) each.listener.event(block, body);
    };
    /** The listeners (of `service`; without one: all of them) are not heard now, and are told so if they were told a block. */
    const notHeard = (service?: string) => {
        for (const each of [...listeners]) {
            if (service !== undefined && each.listener.service !== service) continue;
            if (!each.hearing) continue;
            each.hearing = false;
            each.listener.heard?.(undefined);
        }
    };
    /**
     * The one filter of each of `services` that has a listener is sent AGAIN, in the place of what the socket has
     * for it at the node: a plugin's subscription to it that is over. Nothing is sent for a service nobody here
     * listens to. Whether anything was to be put back.
     */
    const putBack = (services: string[]) => {
        const filters = [...new Set(services)].flatMap((service) => merged(service) ?? []);
        if (filters.length > 0 && open) socket!.send(deps.codec.pack({ subscribe: filters }));
        return filters.length > 0;
    };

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
        notHeard();
        endAll(reason);
        failures += 1;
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
        if (!live) {
            live = true;
            failures = 0;
            on.state({ status: "live" });
        }
        switch (message.type) {
            case "subscribed":
                // The FIRST of a connection answers its first request, which asked for the filters of the
                // listeners there were then. (Every later change of what the socket receives is answered by one
                // too: nothing is missed across those, and nothing is told.)
                for (const each of [...listeners]) {
                    if (!each.awaited) continue;
                    each.awaited = false;
                    each.hearing = true;
                    each.listener.heard?.(message.block);
                }
                return;
            case "result":
                if (wanted.has(message.sub)) on.answer(message.sub, message.block, message.status, message.body);
                return;
            case "events": {
                // Under the node's number for what a `subscribe` asked for (0): what the listeners' filters
                // brought. Under a plugin's number: its subscription, which is its service's one filter now, so
                // the listeners' events of that service come under it too. UNDER WHATEVER NUMBER, each event is
                // handed to the listeners it is for, by its type: also one still on its way under the number of
                // a subscription that is over here (the node does not send it again under another number).
                for (const body of message.bodies) hand(message.block, body);
                if (wanted.has(message.sub)) on.events(message.sub, message.block, message.bodies);
                return;
            }
            case "reset":
                on.reset?.();
                // Events were lost: a listener that is heard is heard from the block the node names on.
                for (const each of [...listeners]) if (each.hearing) each.listener.heard?.(message.block);
                // The node goes on with the filters of the subscriptions that end here. Where one of them took
                // the place of the listeners' filter, that one is put back BEFORE anybody is told: whoever is
                // told may subscribe again in the same turn, and that then takes its place in turn.
                putBack([...wanted.values()].filter((want) => want.sent).map((want) => want.service));
                endAll(failure("reset", "the chain switched forks"));
                return;
            case "gap": {
                const want = wanted.get(message.sub);
                if (!want) return;
                wanted.delete(message.sub);
                // The node sends NOTHING for a subscription it answers so. If it took the place of the
                // listeners' filter for its service, that one is put back; what it would have told meanwhile was
                // not heard, and from which block on it is heard again is not said in a way that can be told
                // from the answer to an earlier request: the listeners of that service count as not heard for
                // the rest of this connection.
                if (putBack([want.service])) notHeard(want.service);
                on.ended(message.sub, failure("reset", "the node no longer keeps the blocks since the answer"));
                return;
            }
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
            // Who everything after is read as, and WHAT THE LISTENERS REGISTERED BY NOW LISTEN FOR, AS A LIST OF
            // ONE FILTER FOR EACH SERVICE: the bits and the kinds of all its listeners OR-ed (`merged`). The node
            // keeps one filter for a service on a socket (packages/local/XEvents/src/XEvents.cpp:182-183: a
            // `subscribe` erases the socket's filter for the service, then adds the one it was sent), so two
            // filters for one service, in this list or in a later message, would leave only the last and end
            // what the other was for: the block event, with which the host knows the head, among them. Whoever
            // listens to more REGISTERS (`register`); nothing else sends a `subscribe`.
            mine.send(
                deps.codec.pack({
                    token: deps.token() ?? "",
                    subscribe: [...new Set(listeners.map((each) => each.listener.service))].flatMap((service) => merged(service) ?? []),
                }),
            );
            for (const each of listeners) each.awaited = true;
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
            if (!open || !want.sent) return;
            // (A service the host itself listens to is not unsubscribed: its listeners' one filter takes the subscription's place again.)
            if (!putBack([want.service])) socket!.send(deps.codec.pack({ unsubscribe: [deps.accountNumber(want.service)] }));
        },
        /**
         * ONE MORE LISTENER OF THE HOST'S OWN. Before the connection is open: it goes with the connection's first
         * request, in its service's one filter (`opened`). On an open connection: that service's one filter is
         * sent again, with this listener's bits and kinds in it; unless a plugin's subscription holds the
         * service's filter now, which is every event of the service already (and whose end puts the merged
         * filter back).
         */
        register(listener: Listener) {
            listen(listener);
            if (!open || [...wanted.values()].some((want) => want.sent && want.service === listener.service)) return;
            socket!.send(deps.codec.pack({ subscribe: [merged(listener.service)!] }));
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
            notHeard();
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
