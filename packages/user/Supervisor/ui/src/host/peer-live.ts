import { boundedBytes, boundedUtf8, record, u8 } from "../../../../../../external/psio/js/src/types";
import { isAccountName } from "../../../../../shared-ui/lib/account-form";
import type { PeerAccess, Visibility } from "./peer-service";
import type { PeerAddress, PeerTransport } from "./peer-transport";

// The peer never chooses the source, destination app, network or instance.
// Only this small, typed envelope and app bytes cross the data channel.
const kinds = ["data", "signal", "invite", "cancel", "decline", "accept", "receipt", "message", "ask", "online", "away"] as const;
type Kind = (typeof kinds)[number];
const token = /^[a-zA-Z0-9_-]{1,96}$/;
const id = /^[0-9a-f]{16}$/;
const limit = 1 << 20;
const wire = record("Live", { kind: u8, call: boundedUtf8(96), data: boundedBytes(limit) });
const empty = new Uint8Array();
const lost = () => Error("Peer unavailable");
type Ring = PeerAddress & { app: string; call: string; data: Uint8Array; delivered: boolean; timer: ReturnType<typeof setTimeout> };
const key = (app: string, account: string, instance: string) => [app, account, instance].join("/");
function valid(kind: Kind, call: string, data: Uint8Array) {
    if (!kind || !(data instanceof Uint8Array) || data.length > limit || typeof call !== "string") return false;
    if (["ask", "online", "away"].includes(kind)) return !data.length && token.test(call);
    return ["invite", "cancel", "decline", "accept"].includes(kind) ? token.test(call) && data.length <= 65536 : call === "";
}
export type LiveOptions = {
    transport: PeerTransport;
    listening(app: string): boolean;
    background(app: string): boolean;
    grant(app: string, account: string): Promise<PeerAccess | undefined>;
    current(app: string, account: string): PeerAccess | undefined;
    post(body: object): void;
    pack(data: Uint8Array): Uint8Array;
};
export function liveChannels(opts: LiveOptions) {
    const { transport, listening, background, current, post } = opts;
    const routes = new Map<string, PeerAddress & { app: string }>();
    const rings = new Map<string, Ring>();
    const probes = new Map<string, { token: string; done: (status: Visibility) => void }>();
    const event = (app: string, value: object) => {
        if (listening(app)) post({ op: "live-event", app, event: value });
    };
    function remember(app: string, account: string, instance: string) {
        const k = key(app, account, instance);
        routes.set(k, { app, account, instance });
        return k;
    }
    function expire(k: string, ring: Ring, cancel: boolean) {
        if (rings.get(k) !== ring) return;
        clearTimeout(ring.timer);
        rings.delete(k);
        const { app, account, instance, call } = ring;
        post({ op: "ring-end", app, account, instance, call });
        if (cancel && ring.delivered) event(app, { from: account, instance, kind: "cancel", data: empty, call });
    }
    function drop(k: string) {
        const ring = rings.get(k);
        if (ring) expire(k, ring, false);
        probes.get(k)?.done("hidden");
        const route = routes.get(k);
        if (route) event(route.app, { account: route.account, instance: route.instance, closed: true });
        routes.delete(k);
    }
    function send(app: string, account: string, instance: string, kind: Kind, call: string, data: Uint8Array) {
        const access = current(app, account);
        if (!access?.receive || (kind === "receipt" && !access.receipts)) throw lost();
        return transport.send(app, account, opts.pack(wire.encodeChecked({ kind: kinds.indexOf(kind), call, data })), instance);
    }
    async function receive(app: string, from: string, instance: string, body: Uint8Array) {
        if (!wire.validate(body).ok) return;
        const frame = wire.view(body),
            kind = kinds[frame.get("kind")],
            call = frame.get("call"),
            data = frame.get("data");
        const access = current(app, from);
        if (!access?.receive || !kind || !valid(kind, call, data)) return;
        const k = remember(app, from, instance);
        if (kind === "ask") {
            if (access.presence !== "hidden") await send(app, from, instance, access.presence, call, empty);
            return;
        }
        if (kind === "online" || kind === "away") {
            const probe = probes.get(k);
            if (probe?.token === call) probe.done(kind);
            return;
        }
        const prior = rings.get(k);
        if (kind === "invite") {
            if (prior || rings.size >= 16 || !access.notify || (!listening(app) && !background(app))) return;
            const ring: Ring = {
                app,
                account: from,
                instance,
                call,
                data: data.slice(),
                delivered: listening(app),
                timer: setTimeout(() => {
                    expire(k, ring, true);
                }, 40000),
            };
            rings.set(k, ring);
            if (background(app)) post({ op: "ring", app, account: from, instance, call });
        } else if (kind === "cancel" && prior?.call === call) expire(k, prior, false);
        if (kind === "message" && access.notify && background(app)) post({ op: "notice", app, account: from, kind: "message" });
        event(app, { from, instance, kind, call, data: data.slice() });
    }
    async function command(app: string, m: Record<string, unknown>) {
        const account = m.account,
            target = m.instance,
            action = m.action;
        if (typeof account !== "string" || !isAccountName(account) || !(target === undefined || (typeof target === "string" && id.test(target))))
            throw lost();
        const access = await opts.grant(app, account);
        if (!listening(app) || !access) {
            if (action === "receipts") return false;
            if (action === "status") return "hidden";
            throw lost();
        }
        if (action === "receipts") return access.receipts;
        if (action !== "connect" && action !== "send" && action !== "status") throw lost();
        const kind = m.kind as Kind,
            call = m.call ?? "",
            data = m.data;
        if (
            action === "send" &&
            (!kinds.slice(0, 8).includes(kind) ||
                typeof call !== "string" ||
                !(data instanceof Uint8Array) ||
                !valid(kind, call, data) ||
                (kind === "receipt" && !access.receipts))
        )
            throw lost();
        const dest = await transport.connect(app, account, target);
        if (!listening(app) || !current(app, account)?.receive) throw lost();
        const { instance } = dest,
            k = remember(app, account, instance);
        if (action === "connect") {
            const binding = transport.binding?.(app, account, instance);
            if (!binding) throw lost();
            return { instance, ...binding };
        }
        if (action === "status") {
            probes.get(k)?.done("hidden");
            return new Promise<Visibility>((resolve) => {
                const tag = crypto.randomUUID();
                const done = (status: Visibility) => {
                    if (probes.get(k)?.token !== tag) return;
                    clearTimeout(timer);
                    probes.delete(k);
                    resolve(status);
                };
                const timer = setTimeout(() => done("hidden"), 1200);
                probes.set(k, { token: tag, done });
                void send(app, account, instance, "ask", tag, empty).catch(() => done("hidden"));
            });
        }
        if (typeof call !== "string" || !(data instanceof Uint8Array)) throw lost();
        const pending = rings.get(k);
        if ((kind === "accept" || kind === "decline") && pending?.call === call) expire(k, pending, false);
        await send(app, account, instance, kind, call, data);
        return true;
    }
    return {
        command,
        receive,
        resume(app: string) {
            for (const r of rings.values())
                if (r.app === app && !r.delivered && listening(app) && current(app, r.account)?.notify) {
                    r.delivered = true;
                    event(app, { from: r.account, instance: r.instance, data: r.data, call: r.call, kind: "invite" });
                }
        },
        decline(app: string, account: string, instance: string, call: string) {
            const k = key(app, account, instance);
            const r = rings.get(k);
            if (!r || r.call !== call || r.app !== app || r.account !== account || r.instance !== instance) return;
            expire(k, r, true);
            if (current(app, account)?.receive) void send(app, account, instance, "decline", call, empty).catch(() => {});
        },
        refresh() {
            for (const [k, r] of routes) {
                const access = current(r.app, r.account);
                if (!access?.receive) {
                    drop(k);
                    continue;
                }
                const ring = rings.get(k);
                if (ring && !access.notify) expire(k, ring, true);
            }
        },
        disconnect(account: string, instance: string) {
            for (const [k, r] of routes) if (r.account === account && r.instance === instance) drop(k);
        },
        close() {
            for (const k of routes.keys()) drop(k);
        },
    };
}
