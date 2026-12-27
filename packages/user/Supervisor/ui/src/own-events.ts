// STOPGAP for gofractally/psibase#2311 phase 4. Everything about it in the
// supervisor is in this file; it is entered from `registerOwnEvents` (main.ts)
// and `ownEventsTokenIs` (supervisor.ts), and deleting it means deleting
// those two calls, `Supervisor.ownEventsIdentity`, and in common-lib
// `messaging/own-events.ts` and `Supervisor.queryOwnService`.
//
// It runs a query against ONE service, the app this supervisor is the frame
// of, over the node's event socket, and relays the answer and the service's
// events from the block after it to that app's page. In the end state of
// #2311 nothing is relayed: the state lives in the app's plugin, under the
// supervisor, and the page is only told that it changed.
//
// Nothing on the socket is JSON. What is sent is the packed (pssz)
// EventSocketRequest of services/local/XEvents.hpp and what arrives is the
// packed EventSocketMessage of psibase/UiEvent.hpp; both are declared below
// with psio's JS and packed and unpacked by it.
//
// What is enforced here, because the node does not enforce it (the user's
// query token is good for any service at the node):
//   - the service is the app of the page's origin, as the supervisor worked
//     it out; a request carries the query's text and names no service and
//     no token;
//   - the token goes to the node and nowhere else;
//   - messages are posted to the parent window with the page's origin as the
//     target; what arrives under another subscription's number is dropped,
//     and so is a body whose service is not the app's.
import {
    type OwnEvents,
    buildOwnEventsMessage,
    isOwnEventsRequest,
} from "@psibase/common-lib/messaging";
import { siblingUrl } from "@psibase/common-lib/rpc";

import { nodeIsFull } from "./node-full";
import { tokenEnded } from "./token-ended";
import { type CallHandler, addCallHandler } from "./window-messaging";

/** Who a request is for, as `Supervisor.ownEventsIdentity` found it. */
export type OwnEventsIdentity = {
    /** The service of the page that asked. */
    app: string;
    /** That page's origin: the only place anything is sent. */
    origin: string;
    /** The signed-in user's query token for `app`; none if nobody is. */
    token: string | undefined;
};

/** What is sent: any of the members, applied by the node in this order. */
export type OwnEventsSocketRequest = {
    /** Who what follows is read as; empty: nobody. */
    token?: string;
    unsubscribe?: bigint[];
    query?: { sub: number; service: bigint; body: string };
};

// psio's JS is not a package of this workspace: it is the source the build
// fetches beside psio's C++ (cmake/PsibaseDependencies.cmake), which is
// what the node packs and unpacks these same records with.
type Psio = typeof import("../../../../../external/psio/js/src/index");

const declare = (psio: Psio) => {
    const { record, field, optional, list, nested, variant } = psio;
    const { bytes, utf8, u8, u16, u32, u64 } = psio;
    // An AccountNumber is its u64.
    const account = u64;
    // The records of the client: they may grow, so they are not `fixed`.
    const EventFilterRequest = record("EventFilterRequest", {
        service: account,
        mask: optional(u64),
        kinds: optional(u8),
    });
    const EventQueryRequest = record("EventQueryRequest", {
        sub: u32,
        service: account,
        target: utf8,
        method: optional(utf8),
        contentType: optional(utf8),
        body: optional(utf8),
        mask: optional(u64),
        kinds: optional(u8),
    });
    const EventSocketRequest = record("EventSocketRequest", {
        token: optional(utf8),
        unsubscribe: optional(list(account)),
        subscribe: optional(list(EventFilterRequest)),
        query: optional(EventQueryRequest),
    });
    // The node's: they may grow too, so neither are they. Each starts with
    // the size of its fixed part, which psio writes and steps over.
    const UiEventBody = record("UiEventBody", {
        service: account,
        type: u64,
        data: field(bytes, { max: 2048 }),
    });
    const EventSocketMessage = variant({
        EventsSubscribed: record("EventsSubscribed", { block: u32 }),
        EventsOfBlock: record("EventsOfBlock", {
            block: u32,
            sub: u32,
            // Each as its bytes: that is how the page is given them.
            events: list(nested(UiEventBody, { deferred: true })),
            // The block's time: its header's, seconds since 1970. The page
            // is not given it.
            time: u32,
        }),
        EventsReset: record("EventsReset", { block: u32 }),
        QueryResult: record("QueryResult", {
            sub: u32,
            block: u32,
            status: u16,
            body: bytes,
        }),
        EventsGap: record("EventsGap", { sub: u32, oldest: u32 }),
    });

    return {
        /** The packed EventSocketRequest. */
        request: ({ token, unsubscribe, query }: OwnEventsSocketRequest) =>
            EventSocketRequest.encodeChecked({
                token: token ?? null,
                unsubscribe: unsubscribe ?? null,
                subscribe: null,
                query: query
                    ? {
                          ...query,
                          // The node runs the query against the service's
                          // `/graphql`; a body is POSTed as
                          // application/graphql.
                          target: "/graphql",
                          method: null,
                          contentType: null,
                          mask: null,
                          kinds: null,
                      }
                    : null,
            }),
        /**
         * One packed EventSocketMessage and the subscription it is for
         * (none: the whole socket), without the bodies that are not
         * `service`'s. `EventsSubscribed` answers a plain subscribe, which
         * is never sent here: it reads as nothing. Throws on bytes that are
         * not the message.
         */
        read: (
            data: ArrayBuffer,
            service: bigint,
        ): { sub?: number; message?: OwnEvents } => {
            const { type, value } = EventSocketMessage.decode(
                new Uint8Array(data),
            );
            switch (type) {
                case "EventsSubscribed":
                    return {};
                case "EventsReset":
                    return { message: { kind: "reset", block: value.block } };
                case "EventsGap":
                    return {
                        sub: value.sub,
                        message: { kind: "gap", block: value.oldest },
                    };
                case "QueryResult": {
                    const { sub, block, status } = value;
                    const body = new TextDecoder().decode(value.body);
                    return {
                        sub,
                        message: { kind: "result", block, status, body },
                    };
                }
                case "EventsOfBlock": {
                    const mine = (body: Uint8Array) =>
                        UiEventBody.validate(body).ok &&
                        UiEventBody.view(body).get("service") === service;
                    const bodies = value.events.filter(mine);
                    const { sub, block } = value;
                    return { sub, message: { kind: "events", block, bodies } };
                }
            }
        },
    };
};

let declared: Promise<ReturnType<typeof declare>> | undefined;
/** Packs what is sent and unpacks what arrives. Loaded when first asked. */
export const ownEventsCodec = () =>
    (declared ??= import("../../../../../external/psio/js/src/index").then(
        declare,
    ));
type Codec = Awaited<ReturnType<typeof ownEventsCodec>>;

/** The page's request: one at a time, since there is one page. */
type Live = {
    id: string;
    origin: string;
    query: string;
    /** Set once the supervisor has said whose request it is. */
    service?: bigint;
    token: string;
    /** The number its query was last sent under; 0: not sent yet. */
    sub: number;
    /** Events that arrived before the answer wait for it. */
    held?: OwnEvents[];
    /** The last block it was sent an answer or events of. */
    block: number;
};

/**
 * The socket: one for the life of this frame, opened when a page first
 * asks and again only if it closed. `token` is who it is signed in as
 * (empty: nobody); `said`, every user's token it was told in its life.
 */
type Socket = {
    socket: WebSocket;
    codec: Codec;
    token: string;
    ready: boolean;
    said: Set<string>;
};

let live: Live | undefined;
let wire: Socket | undefined;
/**
 * THE NODE NO LONGER TAKES THIS TOKEN: it closed a socket of this frame
 * that had said it, with the code for that (token-ended.ts). A new socket
 * that said it again would be closed the same way, and it is the page that
 * asks again, on a timer of its own: so no socket is MADE for a request
 * that brings this same token (registerOwnEvents). Another token, or none,
 * connects as ever. It is forgotten by nothing but another token taking
 * its place: a token does not come back.
 *
 * Remembered only where it is certain which token the close was for: a
 * socket that said ONE user's token in its life (being told it is nobody's
 * is no second one: nobody is never refused). One that said two (the user
 * changed on it) may be closed for the first while the second, which the
 * node may well take, was the last it said: that remembers nothing, and
 * costs one more socket, which says one token only.
 *
 * NOT covered: a request that finds a socket already open says its token
 * on that one, as ever; if it is this token, that costs that socket once.
 */
let refused: string | undefined;
// What to do when the node says something changed (see registerOwnEvents).
let chainMoved: () => void = () => {};
// The page at `origin` is sent an answer or events of `block` (see registerOwnEvents).
let pageSaw: (origin: string, block: number) => void = () => {};
// The node wants a number used once per socket; these are used once at all.
let lastSub = 0;

const tell = (to: { id: string; origin: string }, events: OwnEvents) =>
    window.parent.postMessage(buildOwnEventsMessage(to.id, events), to.origin);

/**
 * The socket closed or cannot be understood: the request ends with it.
 * `full`: the node closed it for having no place for it (node-full.ts),
 * which the page is told, since asking again at once would end the same.
 * `forToken`: the node closed it because it no longer takes a token it
 * said (see `refused`); the page is told nothing new of that.
 */
const closed = (which: Socket, full = false, forToken = false) => {
    if (which !== wire) return;
    wire = undefined;
    if (forToken && which.said.size === 1) refused = [...which.said][0];
    const { socket } = which;
    socket.onopen = socket.onmessage = socket.onclose = socket.onerror = null;
    socket.close();
    const ended = live;
    live = undefined;
    if (ended)
        tell(ended, full ? { kind: "closed", full } : { kind: "closed" });
};

/**
 * Sends the request's query, as whoever its token says, under a number of
 * its own: what is still to arrive under the last one is dropped. The node
 * answers it and subscribes the socket to the service's events from the
 * block after the one it answers at: one request, no gap. A query replaces
 * what the socket had subscribed to of the service, so asking again as
 * another user also ends what was being sent as the last one.
 */
const ask = () => {
    if (!live?.service || !wire?.ready) return;
    const { socket, codec } = wire;
    // Whose socket this is from here on. An empty token signs it out: the
    // query is anonymous and the node sends public events only. A token the
    // node refuses closes the socket, which the page is told.
    //
    // THE TOKEN GOES ALONE, NEVER IN THE QUERY'S MESSAGE, and that is to
    // stay. Alone, a token the node refuses takes the whole socket with it,
    // so `wire.token` is always who the node reads this socket as. In the
    // query's message the node would answer that query 401, apply nothing
    // and keep the socket as whoever it was before: the next query, which
    // carries no token, would be answered as THAT user and relayed to the
    // page of this one.
    if (wire.token !== live.token) {
        if (live.token) wire.said.add(live.token);
        socket.send(codec.request({ token: (wire.token = live.token) }));
    }
    live.sub = ++lastSub;
    live.held = [];
    const { sub, service, query: body } = live;
    socket.send(codec.request({ query: { sub, service, body } }));
};

const received = (from: Socket, data: ArrayBuffer) => {
    if (!live?.service) return;
    const to = live;
    let read: ReturnType<Codec["read"]>;
    try {
        read = from.codec.read(data, live.service);
    } catch {
        return closed(from);
    }
    const message = read.message;
    if (!message || (read.sub !== undefined && read.sub !== to.sub)) return;
    if (message.kind === "result" || message.kind === "events")
        to.block = Math.max(to.block, message.block);
    // The page will read again BECAUSE of these events, and the node sends
    // them before their block is the head a query is answered from: the
    // client host is told the block, and asks for it (host/floor.ts). An
    // answer's block the same; a block with no event of the service raises
    // nothing.
    if ((message.kind === "result" && message.status === 200) || (message.kind === "events" && message.bodies.length > 0))
        pageSaw(to.origin, message.block);
    // Events, a reset, a gap: something changed, and the page will ask its
    // service again because of it. It is not to be answered from memory.
    if (message.kind !== "result") chainMoved();
    if (message.kind === "result") {
        tell(to, message);
        to.held?.forEach((events) => tell(to, events));
        to.held = undefined;
    } else if (message.kind === "events" && to.held) to.held.push(message);
    else tell(to, message);
};

const connect = (codec: Codec) => {
    const socket = new WebSocket(
        siblingUrl(null, "x-events", "/subscribe").replace(/^http/, "ws"),
    );
    socket.binaryType = "arraybuffer";
    const mine: Socket = { socket, codec, token: "", ready: false, said: new Set() };
    wire = mine;
    socket.onopen = () => {
        mine.ready = true;
        ask();
    };
    socket.onmessage = (event) => received(mine, event.data);
    socket.onclose = (event?: CloseEvent) =>
        closed(mine, nodeIsFull(event), tokenEnded(event));
    socket.onerror = () => closed(mine);
};

/** The page stopped, or asked something else: no more of this one. */
const end = () => {
    if (!live) return;
    const { service, sub } = live;
    tell(live, { kind: "closed" });
    live = undefined;
    if (service && sub && wire?.ready)
        wire.socket.send(wire.codec.request({ unsubscribe: [service] }));
};

/**
 * The user's query token for this app as of this page's latest plugin call
 * (`undefined`: signed out). If the page's query was sent as another, the
 * socket is told who it is now (or that it is nobody) and the query is sent
 * again: nothing more is relayed of what was subscribed to as the user
 * before. The page is told `reset`, because what it holds was read as that
 * user, and then the new answer.
 *
 * GAP: this is the only way the supervisor learns of a sign-out or a change
 * of account, so one made elsewhere (another tab, the sign-in page) is not
 * seen until this page next calls a plugin, and one made by a call from this
 * page is seen at the call after it. Pages must therefore also stop and
 * ask again when their own current user changes.
 */
export const ownEventsTokenIs = (token: string | undefined) => {
    if (!live?.service || live.token === (token ?? "")) return;
    live.token = token ?? "";
    if (!live.sub) return;
    tell(live, { kind: "reset", block: live.block });
    ask();
};

/** Takes the page's requests: a query to run and follow, or to stop. */
export const registerOwnEvents = (
    handlers: CallHandler[],
    identify: (callerOrigin: string) => Promise<OwnEventsIdentity>,
    /**
     * Called when the node's word that something changed is passed on to
     * the page (events, a reset, a gap): the supervisor forgets the query
     * answers it remembers, since the page asks again because of it
     * (plugin-host.ts `chainMoved`).
     */
    moved: () => void = () => {},
    /**
     * Called with the page's origin and the block of an answer or of events
     * relayed to it: the client host raises that page view's floor
     * (gofractally/psibase#2425; host/floor.ts).
     */
    saw: (origin: string, block: number) => void = () => {},
) => {
    chainMoved = moved;
    pageSaw = saw;
    return addCallHandler(handlers, isOwnEventsRequest, async (msg) => {
        const request = msg.data;
        if (request.action === "stop") {
            if (live?.id === request.id) end();
            return;
        }
        end();
        const { id, query } = request;
        const mine: Live = {
            id,
            origin: msg.origin,
            query,
            token: "",
            sub: 0,
            block: 0,
        };
        live = mine;
        try {
            const { app, origin, token } = await identify(msg.origin);
            // Loaded only when a page asks.
            const { accountNumber } = await import("../../../CommonApi/common/packages/common-lib/src/account-number");
            const service = accountNumber(app);
            if (service === 0n) throw new Error(`${app} is not an account`);
            const codec = await ownEventsCodec();
            // Stopped, or asked again, in the meantime: it was told so.
            if (live !== mine) return;
            Object.assign(mine, { origin, service, token: token ?? "" });
            if (wire) ask();
            else if (mine.token === refused) {
                // The node closed a socket for this very token: none is
                // made to say it again (see `refused`).
                live = undefined;
                tell(mine, { kind: "closed" });
            } else connect(codec);
        } catch (e) {
            console.error("Supervisor: own events:", e);
            if (live !== mine) return;
            live = undefined;
            tell(mine, { kind: "closed" });
        }
    });
};
