// The ONE event socket of a host (the node's service `x-events`): this is
// rust/psicl/src/events.rs for a browser.
//
// A query sent on the socket is answered at a block and followed by exactly
// the events of its service after that block. Every plugin's subscription
// goes over this one connection, each under a number of its own. Nothing on
// it is JSON: requests and messages are packed (pssz) by codec.ts.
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
//     live", and NO APP DATA IS ASKED AGAIN BECAUSE TIME PASSED: see below;
//   - the chain switched forks (`EventsReset`), or the node no longer keeps
//     the blocks since the answer (`EventsGap`): the socket stays;
//   - the node no longer takes the token the connection said (it closes it
//     with 4401, ../token-ended.ts): NOT MADE AGAIN ON A TIMER. See THE
//     TOKEN'S END below;
//   - the node refused a message for what the page that opened the socket
//     may ask (it closes it with 4403, ../socket-closes.ts): NOT MADE AGAIN
//     AT ALL. See THE PAGE REFUSED below;
//   - the chain goes on from another branch and the node closed the
//     connection for it (1012, ../socket-closes.ts): made again AT ONCE. See
//     ANOTHER BRANCH below.
//
// A NODE THAT HAS NO PLACE IS NOT ASKED ITS QUERIES AGAIN BECAUSE TIME
// PASSED. It said it is full; every subscription asked once more on a timer
// would be a poll of it. Two things happen instead.
//
// 1. A PROBE, on a timer (the owner, 2026-12-20: "bare probe that reads no
//    app data"). 30 to 60 s after the node said it has no place (spread, so
//    that those it turned away do not come back together) a BARE connection
//    is made: it says who it is and sends the filters of the host's own
//    listeners (the one request every connection opens with: one filter for
//    each service the host listens to, the block event's among them; see
//    THE HOST'S OWN LISTENERS below), and NO QUERY. Only when the node says
//    that connection is subscribed (`EventsSubscribed`) is everything that
//    is subscribed to asked on it, the state "live", and a listener told
//    from which block it is heard. A probe the node has no place for
//    (1013), or that is lost on the way, asked no query: nothing is ended,
//    nobody is told, the state stays "not live", and the next probe is
//    scheduled.
//
// 2. A PERSON'S MOMENT, on no timer. Then the node IS asked, on a new
//    connection and with everything subscribed to at its opening, so that
//    what the person looks at is read again (a refresh on action or
//    navigation in place of live updates): a person is there for the answer.
//   - AT ONCE, for what has nothing to show yet: a page connected
//     (`moment(true)`: whoever holds this socket says so), or a query is
//     subscribed to that the node was not asked since it said it has no
//     place (`subscribe`). A view a person opens is not left empty.
//   - AT A MOMENT THAT ONLY ASKS AGAIN (`moment()`: a page called, or its
//     window came to the front) what the node was asked: not sooner than
//     `NO_PLACE_FLOOR_MS` after the node last closed a connection that had
//     asked. That floor is a BOUND on what such moments cause, not a wait
//     that ends in anything: a moment inside it is dropped, and when it is
//     over nothing happens until the next moment. (A probe's end does not
//     move it: a probe asked no query.)
//   - NEVER for a subscription that asks again WHAT THE NODE WAS ASKED
//     since it said it has no place: on the connection it closed saying so
//     (whether the query was still subscribed to at the close or had been
//     let go of) and on every one made since. A plugin subscribes again at
//     once when its subscription ends, answered or not; and for an app whose
//     query the service refused, the host passes the plugin's next one on at
//     a moment of that app (host.ts `due`: on no timer). Either is HELD for
//     the next connection that asks. So a node that closes at once is not
//     asked at once, round and round, and nobody's timer asks it its queries.
//     THE LOSS: a query the node was asked in that time, that was let go of
//     and is wanted again, gets nothing new until that next connection (a
//     moment after the floor, a page that connects, another query, a probe
//     the node keeps); its plugin shows what it holds.
// One connection is under way at a time. A moment that comes while a probe
// is under way TAKES THE PROBE'S CONNECTION OVER: what is subscribed to is
// asked on it then (or when it opens), and from there it is a moment's
// connection like any other. No second socket is opened at a node that is
// short of them.
//
// THE TOKEN'S END. A connection the node closed because it no longer takes
// the token it said (after a `token` message it refuses, when it says no
// `EventsSubscribed` first; or at a query, when the token has ended since)
// would be closed the same way if it were made again with that token: on a
// timer that is a loop, with every page told "stale" and "starting" in turn
// for as long as the tab lives. So:
//   - what was subscribed ends in the words of a refused read
//     (`SIGN_IN_REFUSED`: nothing was lost, the sign-in is not taken), and
//     the state told is "stale" with them;
//   - WHOEVER HOLDS THE SOCKET IS TOLD (`refused`), once for the close: it
//     has the token asked for again (host.ts; remote.ts `ask`);
//   - NOTHING IS SCHEDULED then. The next connection is `reconnect`'s, when
//     another token is there; or there is none (`stop`: the session ended);
//   - only where the holder answers that it did NOT ask (it asked a moment
//     ago and does not ask again so soon; or nobody is there to tell), the
//     connection is made again after the pause of a drop: the socket is
//     never left with no connection and nothing that makes one.
// What the node last said of its places it said to that token's connection:
// it is forgotten, and neither a probe nor a moment connects with the token
// the node refused. A probe closed so is not a probe that came to nothing.
//
// THE PAGE REFUSED. The node asks its one rule between two apps' hosts for
// every message that names a service, by where the socket was opened from
// and before it looks at any token; a message the rule refuses, with no
// query in it, closes the connection with 4403. A connection made again
// from the same place, with the same subscriptions, would be closed the
// same way, whatever token it said: on a timer that is the node asked every
// few seconds for as long as the tab lives, which its rule forbids. (No
// socket of this host can meet the close as the node is today: the host's
// socket is opened at the supervisor's origin, which the rule lets through.
// This is the defence for the day one can.) So THE SOCKET RESTS, for as long
// as this host lives:
//   - what was subscribed ends ONCE, in the host's own sentence
//     (`NO_LIVE_UPDATES`), and the state told is "not live" with it, once;
//   - NOTHING IS SCHEDULED, and NOTHING MAKES A CONNECTION AGAIN: not another
//     token (`reconnect`), not a person's moment, not a query nobody asked
//     before, not a probe's timer set earlier (`connect` makes none);
//   - nobody is asked for a token (`refused` is not told): signing in again
//     does not change what a page may ask;
//   - A LATER SUBSCRIPTION IS KEPT AND NOT SENT: its call stays open and is
//     told nothing more (the state says why, and it was said);
//   - the close's number and the node's words go to the console, once, and
//     to no page and no plugin.
// A probe closed so is not a probe that came to nothing either. (A message
// WITH a query the rule refuses is answered 403 under the query's number,
// and the socket stays: `answer`, which the host fails that one call for.)
//
// ANOTHER BRANCH. Where the chain goes on from another branch, the node
// closes each socket whose token it looked at in a block of the branch it
// left, with the ordinary code 1012. Nothing says that the token ended and
// nothing dropped. A connection THE NODE HAD SAID IS SUBSCRIBED is made
// again AT ONCE: no pause, the count of failures as it was, no token asked
// of anybody, and the state told is "connecting", not "stale". What was
// subscribed ends as at the node's reset notice, the holder told first
// (`reset`, with no block named: 0), and whoever made it asks again; that
// goes with the new connection. One the node had NOT said is subscribed
// takes the pause of a drop, which grows: a node that closes every
// connection so is not asked round and round.
//
// THE TIMERS, and what each asks:
//   - after a DROPPED connection (any close but 1013, the token's end, the
//     page refused and a kept connection's 1012, or one that could not be
//     made): the next one, after a pause that grows to 10 s. A connection
//     that was lost is being made again; it is no poll of a node that said
//     no. ONE SUCH TIMER AT A TIME: a drop while one is set sets no second.
//   - after THE TOKEN'S END: none; unless the holder did not ask, then the
//     pause of a drop.
//   - after THE PAGE REFUSED: none, and none that was set before makes a
//     connection.
//   - after a kept connection's close for ANOTHER BRANCH: none; the next
//     connection is made in the same turn.
//   - after a close for HAVING NO PLACE: the probe, 30 to 60 s on, and the
//     next after each probe that came to nothing. THIS IS THE ONE TIMER THAT
//     ASKS A NODE THAT SAID NO, by the owner's word; what it asks is whether
//     there is a place, and no app data.
//   - for a connection opened ahead (`prepare`): it is closed if nothing
//     took it within `PREPARED_MS`. It runs once and asks nothing.
//
// THE STATE that is told (`SocketState`):
//   "connecting"  a connection is being made, or is made and the node has
//                 not said yet that it is subscribed;
//   "live"        THE NODE SAID THIS SOCKET IS SUBSCRIBED (`EventsSubscribed`,
//                 its answer to the listeners' filters, the block's among
//                 them, which every connection sends first): events
//                 follow. An answer to a query does not say so: a node at
//                 its limit answers too, and then closes. A connection on
//                 which no query was asked (the head and the host's other
//                 listeners alone) is live the same way: their filters are
//                 a subscription, and a socket the node subscribed stays
//                 subscribed for the queries asked on it later;
//   "stale"       the connection dropped: it is made again after the pause.
//                 Or, with the words of a refused read for its reason, the
//                 node no longer takes the token: THE TOKEN'S END, above;
//   "not live"    the node closed it for having no place (1013). It stays
//                 so, through every probe and every attempt a moment
//                 makes, until the node says a connection is subscribed
//                 ("live") or a moment's connection drops ("stale"): an
//                 attempt is not a change of state, and nobody is told of
//                 one ("connecting" is not said, and "not live" is not said
//                 again for the same reason). Or, with `NO_LIVE_UPDATES`
//                 for its reason, the node refused the page: THE PAGE
//                 REFUSED, above; it stays so for good.
//
// THE HOST'S OWN LISTENERS (`register`) travel on the same connection: events
// of a service that the host itself listens to, whether or not a plugin
// subscribed to it. The reader of the node's block event is the first of
// them, and one like any other.
//
// THE NODE KEEPS ONE FILTER FOR A SERVICE ON A SOCKET
// (packages/local/XEvents/src/XEvents.cpp `recv`: a `subscribe` erases the
// socket's filter for the service and adds the new one; a `query` does the
// same once it has answered; an `unsubscribe` removes it whoever asked). So:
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
//
// THEY ARE EVERY CONNECTION'S FIRST REQUEST, A PROBE'S TOO: the one filter
// of each service the host listens to, the block event's among them. A
// filter of events is no query: it reads no app data. The node's word that
// the connection is subscribed (`EventsSubscribed`) is its answer to that
// request, and NOTHING IS SAID BEFORE IT: not "live", and to no listener a
// block it is heard from (`heard`). A listener registered while a probe is
// open has its service's filter sent on it like on any open connection:
// that is no query either, no timer caused it, and it is told a block with
// the next connection.
import { fullWaitMs } from "../node-full";
import { CLOSE_BETWEEN_HOSTS, CLOSE_BRANCH_SWITCHED } from "../socket-closes";
import { CLOSE_TOKEN_ENDED } from "../token-ended";
import { NO_LIVE_UPDATES, SIGN_IN_REFUSED, failure } from "./failure";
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
    /** The host's clock, in ms. Read at a moment, to hold the floor (`NO_PLACE_FLOOR_MS`); nothing is scheduled by it. */
    now(): number;
    /** In [0, 1): spreads the probes of a node that has no place over 30 to 60 s (../node-full.ts). None: `Math.random`. */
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
    /** The chain's head moved to `block`, whose time is `time` (seconds since 1970). */
    head(block: number, time: number): void;
    answer(sub: number, block: number, status: number, body: Uint8Array): void;
    /** `time`: the block's, seconds since 1970, as the node said it with the events. */
    events(sub: number, block: number, time: number, bodies: Uint8Array[]): void;
    /**
     * The subscription is over; `reason` is a failure with a kind. `unsent`: its query was sent on no connection,
     * and it ends where the subscriptions are ended together: with a connection, with an attempt at one, or AT THE
     * NODE'S RESET NOTICE ON A PROBE'S CONNECTION (a probe holds the queries back; no connection and no attempt ends
     * there). Never said of one that ends another way (another took its place; the node no longer keeps its
     * blocks), sent or not.
     */
    ended(sub: number, reason: string, unsent: boolean): void;
    /**
     * The node's reset notice (the chain switched forks; `block`: the block it names, the last that did not change), told once, before the subscriptions are ended for it.
     * Told the same way, with 0 (no block is named), where the node closed a connection it had kept because the chain goes on from another branch (ANOTHER BRANCH, at the top).
     */
    reset?(block: number): void;
    /**
     * THE NODE NO LONGER TAKES THE TOKEN THIS CONNECTION SAID (it closed it with `CLOSE_TOKEN_ENDED`): told ONCE for
     * each such close, after the subscriptions ended and the state was told. THE ANSWER SAYS WHETHER THE TOKEN IS
     * BEING ASKED FOR AGAIN. True: the socket schedules nothing, and the next connection is `reconnect`'s (another
     * token), or there is none (`stop`). Anything else (it was asked for a moment ago and is not again so soon):
     * the socket connects again after the pause of a drop. Not given: as if it answered so.
     */
    refused?(): boolean | void;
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

/** How long a connection opened ahead (`prepare`) is kept for a subscription that has not come. */
export const PREPARED_MS = 10_000;
/**
 * The least time between the node's close of a connection that had asked, for having no place (1013), and a
 * connection that a person's moment makes only to ask the same again (`moment`). A bound, not a timer: nothing is
 * scheduled for it, and nothing happens when it is over.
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
     * THE NODE'S LAST WORD WAS THAT IT HAS NO PLACE (1013): when it said so to a connection that had asked, by the
     * host's clock, and the reason that was told. Set from that close until a connection is subscribed or a
     * moment's connection drops; while it is set the state is "not live", and a connection is made by the probe's
     * timer (bare), at a moment (`moment`) or for a query the node was not asked in that time (`subscribe`).
     */
    let noPlace: { at: number; reason: string } | undefined;
    /**
     * THE NODE CLOSED THE LAST CONNECTION BECAUSE IT NO LONGER TAKES THE TOKEN, AND NOTHING IS SCHEDULED: the holder
     * has the token asked for again (`tokenRefused`). While it is set there is no connection and no timer of this
     * socket's, and `reconnect` makes the next connection. Unset by every connection that is made.
     */
    let tokenAwaited = false;
    /**
     * THE NODE CLOSED A CONNECTION FOR WHAT THE PAGE THAT OPENED IT MAY ASK, AND THE SOCKET RESTS (`pageRefused`): set
     * once and never unset. While it is set `connect` makes no connection, whoever asks it to and whatever timer
     * was set before; what is subscribed to meanwhile is kept and not sent.
     */
    let rests = false;
    /**
     * THE CONNECTION UNDER WAY IS A PROBE: bare. Who this is and the listeners' filters (the request every connection
     * opens with, the block's among them; and a service's filter again if a listener of it is registered meanwhile)
     * are all that is sent on it, and NO QUERY, until the node says it is subscribed (then everything wanted is
     * asked, and it is a connection like any other) or a moment takes it over (`takeOver`). While it is set no
     * query is sent on the connection. Set for each connection as it is made (`connect`), and read only while
     * there is one.
     */
    let probing = false;
    /** Counts the probes scheduled: a timer that is not the last one scheduled does nothing. */
    let probes = 0;
    /**
     * A DROP'S RETRY IS SET AND HAS NOT RUN (`lost`). While it is so, another drop sets none: two attempts can fail
     * in one turn (the making of each throws), and with two timers the later one's connection takes the place of the
     * earlier one's, which nothing closes.
     */
    let retrying = false;
    /**
     * WHAT THE NODE WAS ASKED AND DID NOT KEEP, by service (the last query a service): every query sent on a
     * connection the node had not said is subscribed, and whatever a close for having no place ended (sent or not,
     * and also on a connection it had kept till then). Emptied when the node says a connection is subscribed and
     * when one drops: it is of the time the node has no place, and read only then (`noPlace`). A subscription that
     * asks one of these again is HELD for the next connection that asks. It is what a plugin does at once when its
     * subscription ends (it was answered, and the answer stands as a snapshot; or the node closed before it
     * answered, and would again), and what the host passes on at a moment for an app whose query the service refused
     * (host.ts `due`: let go of BEFORE the node's close, so no close ended it). One for anything else has
     * nothing to show yet, and is asked at once (`subscribe`).
     */
    const asked = new Map<string, Wanted>();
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
            if (head) on.head(head.block, head.time);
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
        // (On a connection the node keeps, what is asked is followed: only what the close ends is of the record.)
        if (!live) asked.set(want.service, want);
    };

    // Every subscription ends with `reason`. The list is emptied BEFORE anybody is told: whoever is told
    // may ask again in the same turn (a plugin may ask again at once), and what it asks then is of the
    // next connection, not of the list being ended. Each is told whether its query was sent on any connection: one
    // that was only listed, while nothing was open or a probe held it back, ends here `unsent`.
    // EVERY ONE IS TOLD, WHATEVER THE TELLING OF ANOTHER THROWS (whoever is told carries out its plugin's turn, which
    // can throw): the first throw is kept, and comes up once all were told. WHOEVER CALLS THIS DOES WHAT FOLLOWS THE
    // ENDING IN A `finally`: it is done whatever comes up here, and the throw comes up after it. (The node's reset
    // notice has nothing after the ending, and no `finally`.) THE STATE'S TELLING IS CARRIED PAST IN THE SAME WAY
    // WHEREVER THE SOCKET DOES SOMETHING AFTER IT (a drop's retry, the next probe, the asking of the token's holder,
    // the making of a connection, the telling of the listeners): whoever is told a state tells the pages, which can
    // throw, and what comes after the telling stands in a `finally` of its own. Where an ending and a telling both
    // throw, the later throw is the one that comes up. ANOTHER STEP OF WHAT FOLLOWS THAT THROWS ITSELF (the holder's
    // answer, the making of the next connection) is not carried past: its throw comes up in the kept one's place,
    // and the rest of what follows is not done.
    const endAll = (reason: string) => {
        const ending = [...wanted];
        wanted.clear();
        const thrown: unknown[] = [];
        for (const [sub, want] of ending) {
            try {
                on.ended(sub, reason, !want.sent);
            } catch (error) {
                thrown.push(error);
            }
        }
        if (thrown.length > 0) throw thrown[0];
    };

    // THE NEXT PROBE of a node that has no place: one bare connection, 30 to 60 s on. Each one scheduled takes the
    // place of the one before (the spacing counts from the node's last no), and it is made only if the node's last
    // word is still that, and nothing is under way (a connection under way schedules the next when it ends so).
    // (After `stop` nothing connects: `connect` sees to that.)
    const scheduleProbe = () => {
        const mine = ++probes;
        deps.setTimeout(
            () => {
                if (mine === probes && noPlace && !socket) connect(true);
            },
            fullWaitMs((deps.random ?? Math.random)()),
        );
    };

    /** The pause before a connection is made again after one that failed: it grows with each failure in a row, to 10 s. */
    const pause = () => Math.min(10_000, 500 * 2 ** Math.min(failures, 5));

    const lost = (reason: string, notLive: boolean) => {
        if (stopped) return;
        const probe = probing;
        socket = undefined;
        open = false;
        live = false;
        // (No listener is heard on a connection that is gone. A probe's were not told a block: it ends before the
        // node says it is subscribed, so this tells nobody anything there.)
        notHeard();
        // A PROBE CAME TO NOTHING (the node has no place still, or the probe was lost on the way). It asked no query:
        // nothing is ended, nobody is told, the floor is where it was, and the next one is scheduled.
        if (probe) return scheduleProbe();
        if (notLive) {
            // THE NODE HAS NO PLACE. No app data is asked again because time passed: the next connection that asks
            // is a moment's, or a new query's; the timer's is a bare probe (see the top). It is no failure of the
            // connection either: it does not lengthen the pause after a drop. And a state is told when it changes:
            // an attempt that ended as the one before tells nobody anything.
            // (Noted BEFORE the subscriptions are ended: whoever is told may subscribe again in the same turn.)
            const told = noPlace?.reason === reason;
            noPlace = { at: deps.now(), reason };
            for (const want of wanted.values()) asked.set(want.service, want);
            try {
                endAll(reason);
            } finally {
                try {
                    if (!told) on.state({ status: "not live", reason });
                } finally {
                    // (Whatever the telling throws: with no probe scheduled, nothing asks this node by itself again.)
                    scheduleProbe();
                }
            }
            return;
        }
        // A LOST CONNECTION is made again, after a pause that grows: that is no poll of a node that said no.
        noPlace = undefined;
        asked.clear();
        try {
            endAll(reason);
        } finally {
            // (THE NEXT ATTEMPT AFTER A LOST CONNECTION IS SCHEDULED HERE AND NOWHERE ELSE: a subscribe only lists
            // then, and a moment asks only a node that said it has no place.)
            failures += 1;
            try {
                on.state({ status: "stale", reason });
            } finally {
                // (Whatever the telling throws: with no retry set, nothing makes this connection again. ONE RETRY AT A
                // TIME: the one that is set makes the next attempt for this drop too.)
                if (!retrying) {
                    retrying = true;
                    deps.setTimeout(() => {
                        retrying = false;
                        connect();
                    }, pause());
                }
            }
        }
    };

    /**
     * THE NODE CLOSED THE CONNECTION BECAUSE IT NO LONGER TAKES THE TOKEN IT SAID (THE TOKEN'S END, at the top). A
     * probe's too: the node answered who the probe said it is, which is not a probe that came to nothing.
     */
    const tokenRefused = () => {
        if (stopped) return;
        socket = undefined;
        open = false;
        live = false;
        notHeard();
        // (What the node last said of its places it said to this token's connection: forgotten, so that neither the
        // probe's timer nor a moment connects with the token it refused. BEFORE anybody is told: whoever is told may
        // subscribe again in the same turn, and what it asks then is held for the next connection.)
        noPlace = undefined;
        asked.clear();
        try {
            endAll(SIGN_IN_REFUSED);
        } finally {
            // (THE STATE FIRST, THEN THE HOLDER: the holder may make the next connection from inside its answer, and
            // that one's "connecting" is the later word. The holder is asked whatever the telling throws: unasked,
            // nothing notes that the next connection is `reconnect`'s, and a renewed sign-in connects nothing.)
            try {
                on.state({ status: "stale", reason: SIGN_IN_REFUSED });
            } finally {
                // THE HOLDER IS TOLD, once for this close. (Noted first that the next connection is `reconnect`'s:
                // the holder may know another token already, and say so from inside this call.)
                tokenAwaited = true;
                const asks = on.refused?.() === true;
                // It has the token asked for: nothing is scheduled. (Or a connection was made, or the socket
                // stopped, from inside that call: nothing is left to do either.) NOBODY ASKS FOR THE TOKEN NOW: the
                // connection is made again after the pause of a drop.
                if (!asks && tokenAwaited && !stopped) {
                    tokenAwaited = false;
                    failures += 1;
                    deps.setTimeout(connect, pause());
                }
            }
        }
    };

    /**
     * THE NODE CLOSED THE CONNECTION FOR WHAT THE PAGE THAT OPENED IT MAY ASK (THE PAGE REFUSED, at the top). A probe's
     * too: the node answered by its rule, which is not a probe that came to nothing, and no next one is scheduled.
     * `text`: the node's words, for the console alone.
     */
    const pageRefused = (text: string) => {
        if (stopped) return;
        socket = undefined;
        open = false;
        live = false;
        notHeard();
        // (BEFORE anybody is told: whoever is told may subscribe again in the same turn, and that connects nothing.)
        rests = true;
        // (The number and the node's words: for whoever reads the console, and for no page and no plugin.)
        const close = `${CLOSE_BETWEEN_HOSTS} ${text}`.trim();
        console.warn(`Supervisor: the node closed the event socket for what this page may ask (${close}): it is not made again`);
        try {
            endAll(NO_LIVE_UPDATES);
        } finally {
            on.state({ status: "not live", reason: NO_LIVE_UPDATES });
        }
    };

    /**
     * THE NODE CLOSED A CONNECTION IT HAD SAID IS SUBSCRIBED BECAUSE THE CHAIN GOES ON FROM ANOTHER BRANCH (ANOTHER
     * BRANCH, at the top). THIS IS NOT A FAILURE: nothing dropped, so there is no pause, the count of failures is as
     * it was, nobody is asked for a token and no state but the next connection's "connecting" is told.
     */
    const branchLeft = () => {
        if (stopped) return;
        socket = undefined;
        open = false;
        live = false;
        notHeard();
        // As at the node's reset notice: the holder first, once, then the subscriptions. (The close names no block.)
        on.reset?.(0);
        try {
            endAll(failure("reset", "the chain switched forks"));
        } finally {
            if (!socket) connect();
        }
    };

    const received = (data: ArrayBuffer) => {
        let message;
        try {
            message = deps.codec.unpack(data);
        } catch (error) {
            // A message that cannot be read is NOT dropped in silence: with it dropped the state stayed
            // "live" and every view kept its first answer for good, with nothing to say why. The node and
            // the Supervisor are of one release, so this is a node that is not this Supervisor's: the
            // connection is closed, every subscription ends with the reason, and the state says "not live".
            const mine = socket;
            try {
                lost(
                    failure(
                        "host",
                        `the node sent a message this page's software cannot read (${error instanceof Error ? error.message : String(error)}): they are different versions. Reload the page; if this stays, the node needs updating. What is shown is not live.`,
                    ),
                    true,
                );
            } finally {
                // (Closed whatever the ending of the subscriptions throws: it is this socket's no longer, and nothing
                // else closes it.)
                mine?.close();
            }
            return;
        }
        switch (message.type) {
            case "subscribed": {
                // THE NODE'S WORD THAT THIS SOCKET IS SUBSCRIBED: its answer to the listeners' filters (the block's
                // among them), which are the first thing sent on every connection (`opened`). Only now is the state
                // "live". A socket the node has no place for is told nothing of the kind: its queries are answered
                // (`result`, below) and it is closed with 1013, so an answer says nothing of whether events will follow.
                const first = !live;
                if (first) {
                    live = true;
                    failures = 0;
                    noPlace = undefined;
                    asked.clear();
                    // (A PROBE FOUND A PLACE: what is subscribed to is asked now, as at the opening of any other.)
                    if (probing) takeOver();
                }
                try {
                    if (first) on.state({ status: "live" });
                } finally {
                    // The FIRST of a connection answers its first request, which asked for the filters of the
                    // listeners there were then. (Every later change of what the socket receives is answered by one
                    // too: nothing is missed across those, and nothing is told.) (Whatever the telling throws: a
                    // listener that is told no block here counts as not heard on a connection that brings its events.)
                    for (const each of [...listeners]) {
                        if (!each.awaited) continue;
                        each.awaited = false;
                        each.hearing = true;
                        each.listener.heard?.(message.block);
                    }
                }
                return;
            }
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
                if (wanted.has(message.sub)) on.events(message.sub, message.block, message.time, message.bodies);
                return;
            }
            case "reset":
                on.reset?.(message.block);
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
                on.ended(message.sub, failure("reset", "the node no longer keeps the blocks since the answer"), false);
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

    // A MOMENT, OR THE NODE'S WORD THAT IT IS SUBSCRIBED, ENDS A PROBE'S HOLDING BACK OF THE QUERIES: the connection
    // under way is a connection like any other from here. What is subscribed to is asked on it now, or when it
    // opens (`opened`).
    const takeOver = () => {
        probing = false;
        if (open) for (const [sub, want] of wanted) sendQuery(sub, want);
    };

    /** `probe`: a bare connection (see the top); made only where the node's last word is that it has no place. */
    function connect(probe = false) {
        // (Nor where the node refused the page: the socket rests, whoever asks and whatever timer was set before.)
        if (stopped || rests) return;
        tokenAwaited = false;
        try {
            // (An attempt at a node that said it has no place is no change of state: "not live" until it is subscribed or drops.)
            if (!noPlace) on.state({ status: "connecting" });
        } finally {
            // (Whatever the telling throws: whoever calls this has set nothing else that makes the connection.)
            make(probe);
        }
    }

    /** THE CONNECTION OF `connect` IS MADE: one taken from `prepare`, or a new one; where none can be made, that is a lost connection. */
    function make(probe: boolean) {
        probing = probe;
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
            // keeps one filter for a service on a socket (packages/local/XEvents/src/XEvents.cpp, where a
            // message's `subscribe` is done: it erases the socket's filter for the service, then adds the one
            // it was sent), so two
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
            // (A PROBE SENDS NO QUERY: the request above, the listeners' filters, is what it opens with, and what is
            // subscribed to is asked when the node says it is subscribed, or a moment takes it over: `takeOver`.)
            if (!probing) for (const [sub, want] of wanted) sendQuery(sub, want);
        };
        mine.onopen = opened;
        mine.onmessage = (event) => {
            if (socket === mine && event.data instanceof ArrayBuffer) received(event.data);
        };
        mine.onerror = () => undefined; // a close follows
        mine.onclose = (event) => {
            if (socket !== mine) return;
            const text = event?.reason ?? "";
            // (A connection the node had not said is subscribed, closed so, is a drop: its pause grows, below.)
            if (event?.code === CLOSE_BRANCH_SWITCHED && live) return branchLeft();
            switch (event?.code) {
                // (By the number alone: the words that come with it are the node's to change.)
                case CLOSE_TOKEN_ENDED:
                    return tokenRefused();
                case CLOSE_BETWEEN_HOSTS:
                    return pageRefused(text);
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
            // THE NEW ONE IS LISTED, AND SENT WHERE IT CAN BE, BEFORE ANYBODY IS TOLD THAT IT TOOK ANOTHER'S PLACE:
            // whoever is told may subscribe again in the same turn (a plugin may ask again at once), and what it asks
            // then takes THIS one's place in its turn. (Told first, that newer call was listed and sent first and
            // this one after it: two of one service followed, the older asked last. `endAll` empties its list first
            // for the same reason.)
            const replaced = [...wanted].filter(([, want]) => want.service === service).map(([old]) => old);
            for (const old of replaced) wanted.delete(old);
            const want: Wanted = { service, query, ...(door ? { door } : {}), sent: false };
            wanted.set(sub, want);
            // (Never `unsent`, whether the replaced one was sent or only listed: it ends with no connection's end.)
            const tell = () => {
                for (const old of replaced) on.ended(old, failure("host", "replaced by a newer subscription"), false);
            };
            try {
                if (!started) {
                    started = true;
                    connect();
                } else if (open && !probing) sendQuery(sub, want);
                // THE NODE SAID IT HAS NO PLACE, and this is not a query it was asked in that time: whoever asks has
                // nothing to show for it. Asked at once, whatever the floor: on a new connection, or on the probe's if
                // one is under way. (One it was asked is held, and a probe stays bare for it: see the top. Where a
                // connection that asks is under way and not open yet, there is nothing to take over: it goes at the opening.)
                else if (noPlace) {
                    const before = asked.get(service);
                    if (!before || !sameQuery(before, want)) {
                        if (socket) takeOver();
                        else connect();
                    }
                }
            } catch (thrown) {
                // A THROW IN THE SENDING (a connection whose `send` throws) DOES NOT SKIP THE TELLING: the replaced
                // one's place is taken all the same, and its call does not stay open with nothing behind it. The
                // sending's throw is the one that comes up: a throw of the telling's own is dropped here.
                try {
                    tell();
                } catch {
                    // (Dropped: see above.)
                }
                throw thrown;
            }
            tell();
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
         *
         * WHERE THE NODE CLOSED THE LAST CONNECTION FOR ITS TOKEN and nothing is scheduled (`tokenRefused`),
         * there is no connection and no next attempt: THIS MAKES THE CONNECTION, at once. What was subscribed
         * ended at that close; what was asked for since goes with this one.
         */
        reconnect(why: string) {
            // (After `stop` nothing is connected: `connect` makes no connection then.)
            if (tokenAwaited) return connect();
            const mine = socket;
            if (!mine || !open || stopped) return;
            mine.onclose = null;
            try {
                mine.close();
            } catch {
                /* already gone */
            }
            // (A PROBE that said the old token is let go like one that came to nothing: it asked no query, so nothing
            // is ended, and the next one says the new token.)
            if (probing) return lost(failure("lost", why), false);
            socket = undefined;
            open = false;
            live = false;
            notHeard();
            try {
                endAll(failure("lost", why));
            } finally {
                // (Whoever was told may have asked something new in the same turn, which at a node with no place connects by itself.)
                if (!socket) connect();
            }
        },
        /**
         * A PERSON'S MOMENT, said by whoever holds this socket (host.ts). Where the node's last word was that it
         * has no place, it is asked again NOW, with everything that is subscribed to: on a new connection, or on
         * the probe's if one is under way; never while a connection that asks is under way. `page`: a page
         * connected, and has nothing to show yet: at once. Otherwise
         * (a page called its plugin, opened a live query on it, or came to the front) it would only ask again what
         * the node was asked: not within `NO_PLACE_FLOOR_MS` of that word. Nothing is scheduled for a moment:
         * one inside the floor is dropped. Anywhere else (never connected, connecting, live, a drop's retry waiting)
         * a moment does nothing. (A clock that was set back does not hold the floor: the moment connects.)
         */
        moment(page = false) {
            if (!noPlace || (socket && !probing)) return;
            const since = deps.now() - noPlace.at;
            if (!page && since >= 0 && since < NO_PLACE_FLOOR_MS) return;
            if (socket) takeOver();
            else connect();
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
