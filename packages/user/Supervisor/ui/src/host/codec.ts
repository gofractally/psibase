// What is sent on the event socket and what arrives, packed (pssz) and
// unpacked by psio's JS: the records of services/local/XEvents.hpp and
// psibase/UiEvent.hpp. Nothing on the socket is JSON.
//
// These are the declarations of live/psio.ts once more, imported STATICALLY:
// the host also runs in a worker, whose script is one file and cannot load a
// part of itself later.
import * as psio from "../../../../../../external/psio/js/src/index";

const { record, field, optional, list, nested, variant } = psio;
const { bytes, fixedBytes, utf8, u8, u16, u32, u64, i64 } = psio;

// An AccountNumber is its u64.
const account = u64;
// The client's records may grow, so they are not `fixed`; the node's start
// with the size of their fixed part, which psio writes and steps over.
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
    // The request's body as it is: GraphQL text, or a pql request's bytes. (The node's record says a
    // string, which it never reads as text; a string and bytes are packed alike: codec.test.ts.)
    body: optional(bytes),
    mask: optional(u64),
    kinds: optional(u8),
});
const EventSocketRequest = record("EventSocketRequest", {
    token: optional(utf8),
    unsubscribe: optional(list(account)),
    subscribe: optional(list(EventFilterRequest)),
    query: optional(EventQueryRequest),
});
const UiEventBody = record("UiEventBody", {
    service: account,
    type: u64,
    data: field(bytes, { max: 2048 }),
});
const BlockEvent = record("BlockEvent", {
    blockNum: u32,
    time: i64, // microseconds since the epoch
    producer: account,
    commitNum: u32,
    blockId: fixedBytes(32),
    previous: fixedBytes(32),
});
const EventSocketMessage = variant({
    EventsSubscribed: record("EventsSubscribed", { block: u32 }),
    EventsOfBlock: record("EventsOfBlock", {
        block: u32,
        sub: u32,
        // Each as its bytes: that is how a plugin is given them.
        events: list(nested(UiEventBody, { deferred: true })),
        // The block's time: its header's, seconds since 1970.
        time: u32,
    }),
    EventsReset: record("EventsReset", { block: u32 }),
    QueryResult: record("QueryResult", { sub: u32, block: u32, status: u16, body: bytes }),
    EventsGap: record("EventsGap", { sub: u32, oldest: u32 }),
});

/** psibase::eventTypeBits: the low 56 bits say which of a service's events. */
const EVENT_TYPE_BITS = (1n << 56n) - 1n;
/** psibase::blockEventBit, as a mask and as an event's type bits. */
export const BLOCK_EVENT_BIT = 1n << 55n;
/** psibase::eventKindShift: the top 8 bits of an event's type say its kind, one bit for each kind. */
const EVENT_KIND_SHIFT = 56n;
/** psibase::EventKind::ui as a `kinds` bit. */
export const KIND_UI = 1;
/** psibase::EventKind::history as a `kinds` bit. */
export const KIND_HISTORY = 2;

/**
 * Any event's body: whose it is (the NODE's word: no service writes another's name there), of which kind (its
 * kind bit, as in a filter's `kinds`), which of that service's events (its event bit), and its data. None: the
 * bytes are no body.
 */
export const eventOf = (body: Uint8Array): { service: bigint; kinds: number; event: bigint; data: Uint8Array } | undefined => {
    if (!(body instanceof Uint8Array)) return undefined;
    try {
        const row = UiEventBody.view(body);
        const type = row.get("type");
        return { service: row.get("service"), kinds: Number(type >> EVENT_KIND_SHIFT), event: type & EVENT_TYPE_BITS, data: row.get("data") };
    } catch {
        return undefined;
    }
};

/** What may be sent. The node applies the members in this order. */
export type SocketRequest = {
    /** Who everything after is read as; "": nobody. */
    token?: string;
    unsubscribe?: bigint[];
    subscribe?: { service: bigint; mask: bigint; kinds: number }[];
    /**
     * `body` POSTed to `target` on the service's host: GraphQL text (a string) as `application/graphql`,
     * the node's default, or bytes as `contentType` (a pql request to `/pql`: door.ts).
     */
    query?: { sub: number; service: bigint; target: string; body: string | Uint8Array; contentType?: string };
};

/** What arrives. Bodies and answers stay bytes: plugins read them. */
export type SocketMessage =
    | { type: "subscribed"; block: number }
    | { type: "events"; block: number; sub: number; time: number; bodies: Uint8Array[] }
    | { type: "reset"; block: number }
    | { type: "result"; sub: number; block: number; status: number; body: Uint8Array }
    | { type: "gap"; sub: number; oldest: number };

export const socketCodec = {
    /** The packed EventSocketRequest. */
    pack: ({ token, unsubscribe, subscribe, query }: SocketRequest): Uint8Array =>
        EventSocketRequest.encodeChecked({
            token: token ?? null,
            unsubscribe: unsubscribe ?? null,
            subscribe: subscribe ?? null,
            query: query
                ? {
                      sub: query.sub,
                      service: query.service,
                      target: query.target,
                      // POST, as application/graphql: the node's defaults for a query with a body.
                      method: null,
                      contentType: query.contentType ?? null,
                      body: typeof query.body === "string" ? new TextEncoder().encode(query.body) : query.body,
                      mask: null,
                      kinds: null,
                  }
                : null,
        }),

    /** One packed EventSocketMessage. Throws on bytes that are not one. */
    unpack: (data: ArrayBuffer): SocketMessage => {
        const { type, value } = EventSocketMessage.view(new Uint8Array(data));
        switch (type) {
            case "EventsSubscribed":
                return { type: "subscribed", block: value.get("block") };
            case "EventsReset":
                return { type: "reset", block: value.get("block") };
            case "EventsGap":
                return { type: "gap", sub: value.get("sub"), oldest: value.get("oldest") };
            case "QueryResult":
                return { type: "result", sub: value.get("sub"), block: value.get("block"), status: value.get("status"), body: value.get("body") };
            case "EventsOfBlock":
                return {
                    type: "events", block: value.get("block"), sub: value.get("sub"),
                    time: value.get("time"), bodies: Array.from(value.get("events")),
                };
        }
    },

    /**
     * The block a body announces, if it is the node's block event (the
     * transaction service's, with the block event's bit), and its time in
     * whole seconds since 1970 (the event has microseconds). None otherwise.
     */
    blockEvent: (body: Uint8Array, transact: bigint): { block: number; time: number } | undefined => {
        const event = eventOf(body);
        if (event?.service !== transact || event.event !== BLOCK_EVENT_BIT) return undefined;
        try {
            const block = BlockEvent.view(event.data);
            block.get("producer");
            block.get("commitNum");
            block.get("blockId");
            block.get("previous");
            return { block: block.get("blockNum"), time: Number(block.get("time") / 1000000n) };
        } catch {
            return undefined;
        }
    },
};

export type Codec = typeof socketCodec;
