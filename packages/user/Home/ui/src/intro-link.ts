// THE ACCOUNT'S ONE CONNECTION TO A PROVIDER'S INTRODUCER (the node-local service `x-intro`), held by the dock.
//
// Opened with a ticket the supervisor's frame asked for with the account's token (carry.ts `ticket`: the token
// never comes here), kept while there is something to be present for or to send, opened again when it drops.
// Nothing here touches the document or the network itself: the ticket and the socket are handed in, so that this
// is tested without a browser.
import { type IntroCodec, type Message, type Status } from "./intro-wire";

/** A WebSocket, as much of one as is used. */
export interface SocketLike {
    binaryType: string;
    send(data: Uint8Array): void;
    close(): void;
    onopen: ((event: unknown) => void) | null;
    onmessage: ((event: { data: unknown }) => void) | null;
    onclose: ((event: unknown) => void) | null;
    onerror: ((event: unknown) => void) | null;
}

export type Delivery = Extract<Message, { type: "delivery" }>;

export interface Link {
    /** The app labels the connection is present for, from now (the whole set). None, and nothing being sent: it is closed. */
    labels(apps: string[]): void;
    /** Hold a local service subscription without advertising a private peer label. */
    hold?(lost: () => void): () => void;
    /** Passes a blob to (`to`, `app`): to the one instance named, or to all. Resolves with the node's word; rejects when the node could not be reached. */
    send(to: string, app: string, kind: number, data: Uint8Array, instance?: string): Promise<Status>;
    /** Closed for good: what waits is rejected. */
    close(): void;
    /** What it has cost: for a walk that measures. */
    readonly cost: { sent: number; received: number; messagesOut: number; messagesIn: number; opened: number };
}

/** How long the node's word on a blob is waited for. */
export const RESULT_WAIT_MS = 10_000;
/** How long after a drop the connection is opened again: the first, then each longer, to the last. */
export const RETRY_MS = [1000, 2000, 5000, 15_000, 30_000];
/** How long a connection with nothing to be present for stays open after its last send. */
export const IDLE_MS = 20_000;

export const introLink = (deps: {
    /** The account this connection must be: a socket the node says is another's is closed. */
    as: string;
    ticket(): Promise<{ ticket: string; socket: string }>;
    open(url: string): SocketLike;
    /** The packed records, loaded when first needed (./intro-codec.ts). */
    codec(): Promise<IntroCodec>;
    delivery(delivery: Delivery): void;
    /** The node took the connection and gave it this instance id (again, with another, each time it is opened). */
    opened?(instance: string): void;
    later(run: () => void, ms: number): () => void;
}): Link => {
    let wanted: string[] = [];
    /** What the node was last told this socket is present for. */
    let told: string | undefined;
    let socket: SocketLike | undefined;
    let ready = false;
    let connecting = false;
    let over = false;
    let failures = 0;
    let retry: (() => void) | undefined;
    let idle: (() => void) | undefined;
    let nextId = 1;
    type Waits = { resolve(status: Status): void; reject(why: Error): void; stop(): void };
    const waiting = new Map<number, Waits>();
    const queue: { to: string; app: string; kind: number; data: Uint8Array; instance?: string; waits: Omit<Waits, "stop"> }[] = [];
    let codec: IntroCodec | undefined;
    const cost = { sent: 0, received: 0, messagesOut: 0, messagesIn: 0, opened: 0 };

    const listeners = new Set<() => void>();
    const needed = () => listeners.size > 0 || wanted.length > 0 || queue.length > 0 || waiting.size > 0;
    const say = (packed: Uint8Array) => {
        cost.sent += packed.length;
        cost.messagesOut++;
        socket?.send(packed);
    };
    const sendNow = (item: (typeof queue)[number]) => {
        const id = nextId++;
        if (nextId > 0xffff_ffff) nextId = 1;
        const stop = deps.later(() => {
            waiting.delete(id);
            item.waits.reject(new Error("the node did not answer"));
        }, RESULT_WAIT_MS);
        waiting.set(id, { ...item.waits, stop });
        try {
            say(codec!.pack({ send: { id, to: item.to, app: item.app, kind: item.kind, data: item.data, instance: item.instance } }));
        } catch (e) {
            waiting.delete(id);
            stop();
            item.waits.reject(e instanceof Error ? e : new Error("not sent"));
        }
    };
    const tellLabels = () => {
        const now = wanted.join(",");
        if (!ready || now === told) return;
        told = now;
        say(codec!.pack({ present: wanted }));
    };
    const flush = () => {
        if (!ready) return;
        tellLabels();
        for (const item of queue.splice(0)) sendNow(item);
        rest();
    };
    /** Nothing to be present for: the connection goes a while after the last thing was sent on it. */
    const rest = () => {
        idle?.();
        idle = undefined;
        if (over || listeners.size > 0 || wanted.length > 0 || !socket) return;
        idle = deps.later(() => {
            idle = undefined;
            if (!needed()) drop();
        }, IDLE_MS);
    };
    const fail = (why: string) => {
        for (const item of queue.splice(0)) item.waits.reject(new Error(why));
        for (const [id, waits] of [...waiting]) {
            waiting.delete(id);
            waits.stop();
            waits.reject(new Error(why));
        }
    };
    const drop = () => {
        const was = socket;
        socket = undefined;
        ready = false;
        told = undefined;
        const expired = [...listeners];
        listeners.clear();
        for (const lost of expired) lost();
        if (was) {
            was.onopen = was.onmessage = was.onclose = was.onerror = null;
            try {
                was.close();
            } catch {
                // Closed already.
            }
        }
    };
    const dropped = (why: string) => {
        drop();
        connecting = false;
        fail(why);
        if (over || wanted.length === 0 || retry) return;
        const wait = RETRY_MS[Math.min(failures, RETRY_MS.length - 1)];
        failures++;
        retry = deps.later(() => {
            retry = undefined;
            connect();
        }, wait);
    };
    const connect = () => {
        if (over || socket || connecting || !needed()) return;
        connecting = true;
        Promise.all([deps.ticket(), deps.codec()]).then(
            ([{ ticket, socket: at }, records]) => {
                if (over || !connecting) return;
                codec = records;
                if (!needed()) return void (connecting = false);
                let made: SocketLike;
                try {
                    made = deps.open(`${at}?ticket=${encodeURIComponent(ticket)}`);
                } catch {
                    return dropped("the node could not be reached");
                }
                socket = made;
                cost.opened++;
                made.binaryType = "arraybuffer";
                const receive = (message: Message) => {
                    if (socket !== made) return;
                    if (message.type === "hello") {
                        // (The node's word on whose socket this is: only the dock's account's is used.)
                        if (message.account !== deps.as) return dropped("the node took this connection for another account");
                        connecting = false;
                        ready = true;
                        failures = 0;
                        // (A socket just opened is present for nothing.)
                        told = "";
                        deps.opened?.(message.instance);
                        return flush();
                    }
                    if (!ready) return;
                    if (message.type === "result") {
                        const waits = waiting.get(message.id);
                        if (!waits) return;
                        waiting.delete(message.id);
                        waits.stop();
                        waits.resolve(message.status);
                        return rest();
                    }
                    deps.delivery(message);
                };
                // A cold sender or app name may take a directory request. Keep
                // the hello, deliveries and results in socket order while waiting.
                const queued: Uint8Array[] = [];
                let resolving = false;
                const read = (raw: Uint8Array) => {
                    if (socket !== made) return;
                    try {
                        const message = records.unpack(raw);
                        if (!(message instanceof Promise)) return receive(message);
                        resolving = true;
                        void message.then((value) => {
                            resolving = false;
                            receive(value);
                            while (queued.length && !resolving && socket === made) read(queued.shift()!);
                        }, () => {
                            if (socket === made) dropped("the account names could not be loaded");
                        });
                    } catch {
                        dropped("the node said something that is not the introducer's");
                    }
                };
                made.onmessage = (event) => {
                    if (socket !== made) return;
                    const raw = event.data instanceof ArrayBuffer ? new Uint8Array(event.data) : (event.data as Uint8Array);
                    cost.received += raw.length;
                    cost.messagesIn++;
                    if (!resolving) return read(raw);
                    if (queued.length >= 128) return dropped("too many messages waiting for account names");
                    queued.push(raw);
                };
                made.onclose = () => socket === made && dropped("the connection to the node closed");
                made.onerror = () => socket === made && dropped("the node could not be reached");
            },
            () => {
                if (over) return;
                connecting = false;
                fail("no ticket for the node's introducer");
                if (wanted.length === 0 || retry) return;
                const wait = RETRY_MS[Math.min(failures, RETRY_MS.length - 1)];
                failures++;
                retry = deps.later(() => {
                    retry = undefined;
                    connect();
                }, wait);
            },
        );
    };
    return {
        cost,
        hold(lost) {
            listeners.add(lost);
            return () => {
                listeners.delete(lost);
                rest();
            };
        },
        labels(apps) {
            if (over) return;
            wanted = [...new Set(apps)].sort();
            if (ready) {
                tellLabels();
                rest();
            } else connect();
        },
        send(to, app, kind, data, instance) {
            return new Promise<Status>((resolve, reject) => {
                if (over) return reject(new Error("closed"));
                const item = { to, app, kind, data, instance, waits: { resolve, reject } };
                if (ready) {
                    sendNow(item);
                    rest();
                } else {
                    queue.push(item);
                    connect();
                }
            });
        },
        close() {
            over = true;
            retry?.();
            idle?.();
            retry = idle = undefined;
            drop();
            fail("closed");
        },
    };
};
