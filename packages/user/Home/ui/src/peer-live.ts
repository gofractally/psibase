import { appNamePattern, isAccountName } from "../../../../shared-ui/lib/account-form";
import type { Access } from "./peer-privacy";

type Frame = { id: number; app: string };
type Reply = (value: object) => void;
type Ring = { app: string; account: string; instance: string; call: string };
type Policy = {
    user(): string | null;
    state(app: string): "waiting" | "ready" | "denied";
    visible(app: string): boolean;
    background(app: string): boolean;
    permission(app: string, account: string): Promise<Access>;
    send(user: string, command: Record<string, unknown> & { app: string }): boolean;
    ring(app: string, account: string, choose: (open: boolean) => void): () => void;
    open(app: string): void;
};
type Listener = Frame & { user: string; post: Reply; started: boolean; instance?: string };
type Pending = { listener: Listener; action: string; reply: Reply; timer: ReturnType<typeof setTimeout> };
const isDevice = (v: unknown): v is string => typeof v === "string" && /^[a-f0-9]{16}$/.test(v);
const isCall = (v: unknown): v is string => typeof v === "string" && /^[a-zA-Z0-9_-]{1,96}$/.test(v);
const account = (v: unknown): v is string => typeof v === "string" && isAccountName(v);
const isData = (v: unknown): v is Uint8Array => v instanceof Uint8Array && v.buffer instanceof ArrayBuffer && v.byteLength <= 1048576;
const valid = (kind: unknown, call: unknown, bytes: unknown) =>
    isData(bytes) &&
    typeof kind === "string" &&
    (["invite", "decline", "accept", "cancel"].includes(kind)
        ? isCall(call) && bytes.length <= 65536
        : ["data", "message", "receipt", "signal"].includes(kind) && (call === undefined || call === ""));
const validResult = (action: string, value: unknown) => {
    if (action === "present") return isDevice(value);
    if (action === "status") return value === "online" || value === "away" || value === "hidden";
    if (action !== "connect") return typeof value === "boolean";
    const r = value as Record<string, unknown> | null;
    return !!r && isDevice(r.instance) && isData(r.local) && r.local.length === 32 && isData(r.remote) && r.remote.length === 32;
};
const unavailable = { error: "Peer unavailable" };

export function livePeers(policy: Policy) {
    let sequence = 0;
    const listeners = new Map<string, Listener>();
    // Like dock.peer, expose apps that have actually subscribed to the settings UI.
    // Discovery grants neither a media permission nor a background subscription.
    const seen = new Map<string, string>();
    const pending = new Map<number, Pending>();
    const current = (l: Listener) => listeners.get(l.app) === l && policy.user() === l.user && policy.state(l.app) === "ready";
    function finish(id: number, result: object) {
        const task = pending.get(id);
        if (!task) return;
        clearTimeout(task.timer);
        pending.delete(id);
        if (task.listener.user === policy.user()) task.reply(result);
    }
    function drop(l: Listener) {
        if (listeners.get(l.app) !== l) return;
        listeners.delete(l.app);
        for (const [id, request] of pending) if (request.listener === l) finish(id, unavailable);
        if (l.started && policy.user() === l.user) policy.send(l.user, { op: "live", app: l.app, action: "absent", id: ++sequence });
    }
    function dispatch(id: number, task: Pending, fields: object) {
        const l = task.listener;
        if (!current(l)) return drop(l);
        if (task.action === "present") l.started = true;
        if (!policy.send(l.user, { op: "live", app: l.app, id, action: task.action, ...fields })) {
            finish(id, unavailable);
            if (task.action === "present") drop(l);
        }
    }
    function queue(l: Listener, action: string, fields: object, reply: Reply) {
        if (pending.size >= 256) {
            reply(unavailable);
            if (action === "present") drop(l);
            return;
        }
        const id = ++sequence;
        const timer = setTimeout(() => {
            finish(id, unavailable);
            if (action === "present") drop(l);
        }, 30000);
        const request = { listener: l, action, reply, timer };
        pending.set(id, request);
        if (action !== "present" || policy.state(l.app) !== "waiting") dispatch(id, request, fields);
    }
    function message(frame: Frame, input: unknown, post: Reply) {
        const m = input as Record<string, unknown> | null;
        if (m?.dock !== 1 || m.type !== "peer-live") return false;
        if (!Number.isSafeInteger(m.id)) return true;
        const id = m.id,
            reply: Reply = (result) => post({ dock: 1, type: "peer-live-result", id, ...result });
        const { app } = frame,
            user = policy.user(),
            listener = listeners.get(app);
        if (
            !user ||
            !appNamePattern.test(app) ||
            policy.state(app) === "denied" ||
            (listener && (listener.id !== frame.id || listener.user !== user))
        ) {
            reply(unavailable);
        } else if (m.op === "absent") {
            if (listener) drop(listener);
            reply({ value: true });
        } else if (m.op === "present" && !listener) {
            const l = { id: frame.id, app, user, post, started: false };
            listeners.set(app, l);
            queue(l, "present", {}, reply);
        } else if (!listener?.instance || !current(listener)) {
            reply(unavailable);
        } else if (m.op === "present") {
            reply({ value: listener.instance });
        } else if (!account(m.account) || (m.instance !== undefined && !isDevice(m.instance))) {
            reply(unavailable);
        } else if (m.op === "status" || m.op === "receipts" || m.op === "connect") {
            queue(listener, m.op, { account: m.account, ...(m.instance ? { instance: m.instance } : {}) }, reply);
        } else if (m.op === "send" && isData(m.data) && m.data.buffer.byteLength <= 1048576 && valid(m.kind ?? "data", m.call, m.data)) {
            queue(
                listener,
                m.op,
                {
                    account: m.account,
                    kind: m.kind ?? "data",
                    data: m.data,
                    ...(m.instance ? { instance: m.instance } : {}),
                    ...(m.call ? { call: m.call } : {}),
                },
                reply,
            );
        } else reply(unavailable);
        return true;
    }

    type Incoming = Ring & { user: string; hide?: () => void };
    let ringing: Incoming | undefined;
    function silence() {
        ringing?.hide?.();
        ringing = undefined;
    }
    const canAlert = (call: Incoming) =>
        policy.user() === call.user && policy.background(call.app) && policy.state(call.app) === "ready" && !policy.visible(call.app);
    let revision = 0;
    async function alert(call: Incoming) {
        const checked = ++revision;
        if (!canAlert(call)) return silence();
        let access: Access | undefined;
        try {
            access = await policy.permission(call.app, call.account);
        } catch {
            access = undefined;
        }
        if (ringing !== call || revision !== checked) return;
        if (!access?.notify || !access.receive || !canAlert(call)) return silence();
        call.hide ??= policy.ring(call.app, call.account, (open) => {
            if (ringing !== call || !canAlert(call)) return;
            silence();
            if (open) policy.open(call.app);
            else policy.send(call.user, { op: "decline", app: call.app, account: call.account, instance: call.instance, call: call.call });
        });
    }
    function event(m: Record<string, unknown>) {
        const { op, app, id } = m;
        if (typeof app !== "string" || !appNamePattern.test(app)) return;
        if (op === "ring" || op === "ring-end") {
            if (!account(m.account) || !isDevice(m.instance) || !isCall(m.call)) return;
            if (ringing?.app === app && ringing.account === m.account && ringing.instance === m.instance && ringing.call === m.call) {
                if (op === "ring-end") silence();
                return;
            }
            const user = policy.user();
            if (op === "ring" && user && !ringing) {
                ringing = { app, account: m.account, instance: m.instance, call: m.call, user };
                void alert(ringing);
            }
            return;
        }
        const l = listeners.get(app);
        if (!l || !l.started || !current(l)) return;
        if (op === "live-result" && typeof id === "number") {
            const task = pending.get(id);
            if (task?.listener !== l) return;
            if (m.error || !validResult(task.action, m.value)) {
                finish(id, unavailable);
                if (task.action === "present") drop(l);
            } else {
                if (task.action === "present") {
                    l.instance = m.value as string;
                    seen.set(l.app, l.user);
                }
                finish(id, { value: m.value });
            }
        } else if (op === "live-event") {
            const data = m.event as Record<string, unknown> | null;
            if (!data || !isDevice(data.instance)) return;
            if (data.reset === true) {
                l.instance = data.instance;
                l.post({ dock: 1, type: "peer-live-event", event: { reset: true, instance: l.instance } });
                return;
            }
            if (data.closed === true ? !account(data.account) : !account(data.from) || !valid(data.kind, data.call, data.data)) return;
            l.post({ dock: 1, type: "peer-live-event", event: data });
        }
    }
    return {
        event,
        message,
        mediaApps() {
            const owner = policy.user();
            return Array.from(seen, ([app, user]) => user === owner ? app : "").filter(Boolean);
        },
        listening(app: string) {
            const l = listeners.get(app);
            return !!l?.started && current(l);
        },
        gone(id: number) {
            for (const l of listeners.values()) if (l.id === id) drop(l);
        },
        shown() {
            if (ringing && policy.visible(ringing.app)) silence();
        },
        refresh() {
            for (const l of listeners.values()) if (policy.user() !== l.user || policy.state(l.app) === "denied") drop(l);
            for (const [id, request] of pending) if (!request.listener.started && current(request.listener)) dispatch(id, request, {});
            if (ringing) void alert(ringing);
        },
        reset() {
            seen.clear();
            silence();
            for (const l of listeners.values()) drop(l);
        },
    };
}
