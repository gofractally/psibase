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
import { BLOCK_EVENT_BIT, type Codec, KIND_UI } from "./codec";

export type SocketState =
    | { status: "connecting" }
    | { status: "live" }
    | { status: "stale"; reason: string }
    | { status: "not live"; reason: string };

/** A failure with a kind: `kind: text` (psibase_client_plugin::failure). */
export const failure = (kind: string, text: string) => `${kind}: ${text}`;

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
};

type Wanted = { service: string; query: string; sent: boolean };

const BLOCK_SUB = 0;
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
                query: { sub, service: deps.accountNumber(want.service), target: "/graphql", body: want.query },
            }),
        );
        want.sent = true;
    };

    const lost = (reason: string, notLive: boolean) => {
        if (stopped) return;
        socket = undefined;
        open = false;
        live = false;
        for (const sub of [...wanted.keys()]) on.ended(sub, reason);
        wanted.clear();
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
                for (const sub of [...wanted.keys()]) on.ended(sub, failure("reset", "the chain switched forks"));
                wanted.clear();
                return;
            case "gap":
                if (wanted.delete(message.sub))
                    on.ended(message.sub, failure("reset", "the node no longer keeps the blocks since the answer"));
                return;
        }
    };

    function connect() {
        if (stopped) return;
        on.state({ status: "connecting" });
        let mine: SocketLike;
        try {
            mine = deps.connect();
        } catch (e) {
            return lost(failure("lost", String((e as Error)?.message ?? e)), false);
        }
        socket = mine;
        mine.binaryType = "arraybuffer";
        mine.onopen = () => {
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
    }

    return {
        /** `query` (GraphQL text) of `service`, then its events. Replaces the service's earlier one. */
        subscribe(sub: number, service: string, query: string) {
            for (const [old, want] of [...wanted])
                if (want.service === service) {
                    wanted.delete(old);
                    on.ended(old, failure("host", "replaced by a newer subscription"));
                }
            const want = { service, query, sent: false };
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
        /** Drops the connection and makes it again (a new token): what was subscribed ends as lost. */
        reconnect(why: string) {
            const mine = socket;
            if (!mine || stopped) return;
            mine.onclose = null;
            try {
                mine.close();
            } catch {
                /* already gone */
            }
            lost(failure("lost", why), false);
        },
        stop() {
            stopped = true;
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
