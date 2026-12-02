// A host that is NOT in this frame: the messages between the supervisor's
// frame of a tab and the one host its user's tabs share, and both ends.
//
// PLAN A (built): the host runs in a SharedWorker of the supervisor's
// origin, named for the user and the chain, so that every tab of that user
// has one set of plugins and ONE event socket. PLAN B (the same messages
// over a BroadcastChannel to an elected tab) is not built; a browser
// without SharedWorker gets a host in each tab's frame.
//
// What only a document has stays with the frames, and the host asks for it:
//   - who is signed in and their token: said by a frame when it connects
//     (`hello`); the worker is named for that user and takes no other;
//   - the key store: a transaction is sent back to a frame of the app whose
//     page started it (`submit`), which has it signed and says what became
//     of it (`submitted`). With no such frame open, nobody is asking.
// A frame's port has no "closed" event: a frame holds a Web Lock for as long
// as it lives and tells the host its name; the host is granted that lock
// exactly when the frame is gone, and forgets its pages then.
import { failure } from "./events";
import type { Channel, ClientHost, HostErrorCode, Payload, SubmitRequest } from "./host";

export type ToHost =
    | { t: "hello"; user: string; token: string | undefined; chain: string; siblingTemplate: string; lock: string }
    | { t: "attach"; ch: string; app: string }
    | { t: "detach"; ch: string }
    | { t: "call"; ch: string; id: number; method: string; args: string }
    | { t: "submitted"; n: number; ok: true; id: string }
    | { t: "submitted"; n: number; ok: false; error: string }
    /** The user's token, read again from the key store (the answer to `renew`). */
    | { t: "token"; token: string | undefined };

export type FromHost =
    | { t: "payload"; ch: string; payload: Payload }
    /** `ch`: the page of this frame the transaction is for. */
    | { t: "submit"; n: number; ch: string; request: Omit<SubmitRequest, "channel"> }
    /** The node no longer takes the token: read it again and say it (`token`). */
    | { t: "renew" }
    | { t: "refused"; reason: string };

/** Either end's port: a MessagePort, or anything that carries these messages. */
export type Port<In, Out> = {
    post(message: Out): void;
    onMessage(handler: (message: In) => void): void;
};

export const APP_PLACEHOLDER = "x-app-placeholder";

// ------------------------------------------------------------ the host's end

type Connected = { port: Port<ToHost, FromHost>; channels: Map<string, Channel> };

/**
 * Serves every frame that connects with ONE host, made at the first `hello`.
 * `make` is given who it is for and how to have a transaction signed.
 */
export const serveHost = (
    make: (
        hello: Extract<ToHost, { t: "hello" }>,
        services: {
            /** The user's token as it is now. */
            token(): string | undefined;
            submit(request: SubmitRequest): Promise<{ id: string }>;
            /** The node refused the token: the frames are asked for it again. */
            refused(): void;
        },
    ) => Promise<ClientHost>,
    whenGone: (lock: string, run: () => void) => void,
    now: () => number = Date.now,
) => {
    let host: Promise<ClientHost> | undefined;
    let user: string | undefined;
    let chain: string | undefined;
    let token: string | undefined;
    let askedAt = -Infinity;
    const frames = new Set<Connected>();
    let lastSubmit = 0;
    const waiting = new Map<number, { resolve(v: { id: string }): void; reject(e: Error): void; frame: Connected }>();

    // The frame that signs is the one that owns the page the host found to
    // have asked (`request.channel`): never another frame, though it may
    // have a page of the same app. If that frame is gone, nobody signs.
    const submit = (request: SubmitRequest) =>
        new Promise<{ id: string }>((resolve, reject) => {
            let found: { frame: Connected; ch: string } | undefined;
            for (const frame of frames)
                for (const [ch, channel] of frame.channels) if (channel === request.channel) found = { frame, ch };
            if (!found) return reject(new Error(failure("host", `the page of ${request.origin} that asked for this is gone`)));
            const n = ++lastSubmit;
            waiting.set(n, { resolve, reject, frame: found.frame });
            const { channel: _page, ...rest } = request;
            void _page;
            found.frame.port.post({ t: "submit", n, ch: found.ch, request: rest });
        });

    const refused = () => {
        // Asked of every frame, at most once in a while: each reads the
        // key store again and says what it holds now.
        if (now() - askedAt < 5000) return;
        askedAt = now();
        for (const frame of frames) frame.port.post({ t: "renew" });
    };

    const gone = (frame: Connected) => {
        if (!frames.delete(frame)) return;
        void host?.then((h) => frame.channels.forEach((c) => h.detach(c)));
        for (const [n, w] of waiting)
            if (w.frame === frame) {
                waiting.delete(n);
                // The frame that was signing is gone: nothing is known of it.
                w.reject(new Error(failure("unknown-outcome", "the page that was signing this closed")));
            }
    };

    return (port: Port<ToHost, FromHost>) => {
        const frame: Connected = { port, channels: new Map() };
        let greeted = false;
        port.onMessage((message) => {
            if (message.t === "hello") {
                if (user !== undefined && (message.user !== user || message.chain !== chain))
                    return port.post({ t: "refused", reason: "this host is another account's" });
                user = message.user;
                chain = message.chain;
                // Any frame's token is this user's; the newest is used.
                token = message.token ?? token;
                greeted = true;
                frames.add(frame);
                whenGone(message.lock, () => gone(frame));
                host ??= make(message, { token: () => token, submit, refused });
                // A host that could not be made is made again at the next hello.
                host.catch(() => (host = undefined));
                return;
            }
            if (!greeted || !host) return;
            if (message.t === "token") {
                if (message.token && message.token !== token) {
                    token = message.token;
                    void host.then((h) => h.renewed());
                }
                return;
            }
            if (message.t === "submitted") {
                const asked = waiting.get(message.n);
                if (!asked || asked.frame !== frame) return;
                waiting.delete(message.n);
                if (message.ok) asked.resolve({ id: message.id });
                else asked.reject(new Error(message.error));
                return;
            }
            const failed = (ch: string, id: number | undefined, e: unknown) => {
                const text = `the host could not start: ${(e as Error)?.message ?? e}`;
                if (id === undefined)
                    port.post({ t: "payload", ch, payload: { kind: "state", state: { status: "stale", reason: text, user: user ?? "", service: "", session: 0 } } });
                else
                    port.post({ t: "payload", ch, payload: { kind: "reply", id, ok: false, source: "host", code: "unavailable" as HostErrorCode, message: text } });
            };
            if (message.t === "attach") {
                if (frame.channels.has(message.ch)) return;
                const ch = message.ch;
                const channel: Channel = { app: message.app, send: (payload) => port.post({ t: "payload", ch, payload }) };
                frame.channels.set(ch, channel);
                host.then(
                    (h) => frames.has(frame) && frame.channels.get(ch) === channel && h.attach(channel),
                    (e) => failed(ch, undefined, e),
                );
            } else if (message.t === "detach") {
                const channel = frame.channels.get(message.ch);
                frame.channels.delete(message.ch);
                if (channel) void host.then((h) => h.detach(channel));
            } else if (message.t === "call") {
                const channel = frame.channels.get(message.ch);
                if (!channel) return;
                host.then(
                    (h) => h.call(channel, message.id, message.method, message.args),
                    (e) => failed(message.ch, message.id, e),
                );
            }
        });
    };
};

// ----------------------------------------------------------- a frame's end

/** What a frame uses of a host, wherever the host is. */
export type HostLike = Pick<ClientHost, "attach" | "detach" | "call" | "end">;

/** The host behind `port`, for this frame. `sign` has a transaction signed here. */
export const remoteHost = (
    port: Port<FromHost, ToHost>,
    hello: Extract<ToHost, { t: "hello" }>,
    /** Has a transaction signed here, for `channel`: a page of this frame. */
    sign: (request: SubmitRequest) => Promise<{ id: string }>,
    /** The user's token, read again from the key store. */
    renew: () => Promise<string | undefined>,
    refused: (reason: string) => void,
): HostLike => {
    const channels = new Map<string, Channel>();
    const names = new Map<Channel, string>();
    let last = 0;
    port.onMessage((message) => {
        if (message.t === "payload") channels.get(message.ch)?.send(message.payload);
        else if (message.t === "refused") refused(message.reason);
        else if (message.t === "renew")
            renew().then(
                (token) => port.post({ t: "token", token }),
                () => undefined,
            );
        else if (message.t === "submit") {
            const answer = (work: Promise<{ id: string }>) =>
                work.then(
                    ({ id }) => port.post({ t: "submitted", n: message.n, ok: true, id }),
                    (e) => port.post({ t: "submitted", n: message.n, ok: false, error: String((e as Error)?.message ?? e) }),
                );
            // Signed only for a page this frame still has.
            const channel = channels.get(message.ch);
            answer(
                channel
                    ? sign({ ...message.request, channel })
                    : Promise.reject(new Error(failure("host", "the page that asked for this is gone"))),
            );
        }
    });
    port.post(hello);
    return {
        attach(channel) {
            const ch = `${++last}`;
            channels.set(ch, channel);
            names.set(channel, ch);
            port.post({ t: "attach", ch, app: channel.app });
        },
        detach(channel) {
            const ch = names.get(channel);
            if (ch === undefined) return;
            channels.delete(ch);
            names.delete(channel);
            port.post({ t: "detach", ch });
        },
        call(channel, id, method, args) {
            const ch = names.get(channel);
            if (ch === undefined) return;
            port.post({ t: "call", ch, id, method, args });
        },
        end() {
            for (const ch of channels.keys()) port.post({ t: "detach", ch });
            channels.clear();
            names.clear();
        },
    };
};
