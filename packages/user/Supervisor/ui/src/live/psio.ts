// The packed records of the node's event socket, and the ONLY place in
// live/ that imports psio. Nothing on the socket is JSON: what is sent is
// the packed (pssz) EventSocketRequest of services/local/XEvents.hpp and
// what arrives is the packed EventSocketMessage of psibase/UiEvent.hpp.
// All of these records are extensible (each starts with the size of its
// fixed part), which psio writes and steps over.
//
// psio's JS is not a package of this workspace: it is the source the build
// fetches beside psio's C++ (cmake/PsibaseDependencies.cmake), which is
// what the node packs and unpacks these same records with.
type Psio = typeof import("../../../../../../external/psio/js/src/index");

/** What may be sent. The node applies the members in this order. */
export type SocketRequest = {
    /** Who the query that follows is read as; "": nobody. */
    token?: string;
    unsubscribe?: bigint[];
    subscribe?: { service: bigint; mask: bigint; kinds: number }[];
    query?: {
        sub: number;
        service: bigint;
        target: string;
        body: string;
        mask?: bigint;
        kinds?: number;
    };
};

/** What arrives. Bodies and answers stay bytes: plugins read them. */
export type SocketMessage =
    | { type: "subscribed"; block: number }
    | { type: "events"; block: number; sub: number; time: number; bodies: Uint8Array[] }
    | { type: "reset"; block: number }
    | { type: "result"; sub: number; block: number; status: number; body: Uint8Array }
    | { type: "gap"; sub: number; oldest: number };

/** psibase::eventTypeBits: the low 56 bits say which of a service's events. */
const EVENT_TYPE_BITS = (1n << 56n) - 1n;
/** psibase::blockEventBit, as a mask and as an event's type bits. */
export const BLOCK_EVENT_BIT = 1n << 55n;
/** psibase::EventKind::ui as a `kinds` bit. */
export const KIND_UI = 1;

const declare = (psio: Psio) => {
    const { record, field, optional, list, nested, variant } = psio;
    const { bytes, fixedBytes, utf8, u8, u16, u32, u64, i64 } = psio;
    // An AccountNumber is its u64.
    const account = u64;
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
        pack: ({ token, unsubscribe, subscribe, query }: SocketRequest) =>
            EventSocketRequest.encodeChecked({
                token: token ?? null,
                unsubscribe: unsubscribe ?? null,
                subscribe: subscribe ?? null,
                query: query
                    ? {
                          sub: query.sub,
                          service: query.service,
                          target: query.target,
                          // POST, as application/graphql: the node's
                          // defaults for a query with a body.
                          method: null,
                          contentType: null,
                          body: query.body,
                          mask: query.mask ?? null,
                          kinds: query.kinds ?? null,
                      }
                    : null,
            }),

        /** One packed EventSocketMessage. Throws on bytes that are not one. */
        unpack: (data: ArrayBuffer): SocketMessage => {
            const { type, value } = EventSocketMessage.decode(
                new Uint8Array(data),
            );
            switch (type) {
                case "EventsSubscribed":
                    return { type: "subscribed", block: value.block };
                case "EventsReset":
                    return { type: "reset", block: value.block };
                case "EventsGap":
                    return { type: "gap", sub: value.sub, oldest: value.oldest };
                case "QueryResult": {
                    const { sub, block, status, body } = value;
                    return { type: "result", sub, block, status, body };
                }
                case "EventsOfBlock": {
                    // (The time is the block's; no app is passed it.)
                    const { block, sub, events, time } = value;
                    return { type: "events", block, sub, time, bodies: events };
                }
            }
        },

        /**
         * The service that emitted a packed UiEventBody (the node wrote
         * it); none if the bytes are not a body.
         */
        serviceOf: (body: Uint8Array): bigint | undefined =>
            UiEventBody.validate(body).ok
                ? UiEventBody.view(body).get("service")
                : undefined,

        /**
         * The block a body announces, if it is the node's block event (the
         * transaction service's, with the block event's bit): its number
         * and its time in ms since the epoch. None for any other body.
         */
        blockEvent: (
            body: Uint8Array,
            transact: bigint,
        ): { block: number; time: number } | undefined => {
            if (!UiEventBody.validate(body).ok) return undefined;
            const { service, type, data } = UiEventBody.decode(body);
            if (
                service !== transact ||
                (type & EVENT_TYPE_BITS) !== BLOCK_EVENT_BIT ||
                !BlockEvent.validate(data).ok
            )
                return undefined;
            const { blockNum, time } = BlockEvent.decode(data);
            return { block: blockNum, time: Number(time / 1000n) };
        },
    };
};

export type Codec = ReturnType<typeof declare>;

let declared: Promise<Codec> | undefined;
/** Packs what is sent and unpacks what arrives. Loaded when first asked. */
export const liveCodec = (): Promise<Codec> =>
    (declared ??= import(
        "../../../../../../external/psio/js/src/index"
    ).then(declare));
