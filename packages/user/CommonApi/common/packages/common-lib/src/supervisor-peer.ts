// Home authenticates the sending frame. An isolated host may instead supply a private MessagePort.
export type LiveKind = "data" | "signal" | "invite" | "cancel" | "decline" | "accept" | "receipt" | "message";
export type PeerEvent = { from: string; instance: string; data: Uint8Array; kind: LiveKind; call: string };
export type PeerRoute = { instance: string; local: Uint8Array; remote: Uint8Array };
export type LivePeer = ReturnType<typeof supervisorPeer>;
type Closed = { account: string; instance: string };
let sequence = 0;

export function supervisorPeer(port?: MessagePort) {
    const host = window.location.host;
    const origin =
        !port && window.parent !== window && /^https?:$/.test(location.protocol) && host.indexOf(".") > 0
            ? location.protocol + "//home." + host.slice(host.indexOf(".") + 1)
            : "";
    const messages = new Set<(event: PeerEvent) => void>();
    const closed = new Set<(event: Closed) => void>();
    const requests = new Map<number, (value: unknown, error?: string) => void>();
    let open: Promise<string> | undefined;
    let subscribed = false;
    function receive(e: MessageEvent) {
        if (!port && (e.source !== window.parent || !origin || e.origin !== origin)) return;
        const m = e.data;
        if (m?.dock !== 1) return;
        if (m.type === "peer-live-event") {
            const event = m.event;
            if (event?.reset === true && open && typeof event.instance === "string" && /^[0-9a-f]{16}$/.test(event.instance)) {
                open = Promise.resolve(event.instance);
            } else if (event?.closed === true) {
                for (const f of closed) f(event);
            } else if (event?.data instanceof Uint8Array && typeof event.from === "string") {
                for (const f of messages) f(event);
            }
        } else if (m.type === "peer-live-result") requests.get(m.id)?.(m.value, m.error);
        else if (m.type === "background-access-reply") requests.get(m.id)?.(m.status);
    }
    function listen() {
        if (subscribed) return;
        subscribed = true;
        if (port) {
            port.addEventListener("message", receive);
            port.start();
        } else window.addEventListener("message", receive);
    }
    function post(message: object) {
        if (port) port.postMessage(message);
        else if (origin) window.parent.postMessage(message, origin);
        else throw Error("Open this app in Home to use live connections.");
    }
    function request<T>(op: string, fields: object = {}, background = false): Promise<T> {
        listen();
        return new Promise((resolve, reject) => {
            if (requests.size >= 128) return reject(Error("Too many peer requests"));
            const id = ++sequence;
            const timer = setTimeout(() => requests.get(id)?.(undefined, "Peer unavailable"), op === "request" ? 120000 : 32000);
            requests.set(id, (value, error) => {
                requests.delete(id);
                clearTimeout(timer);
                if (error) reject(Error(error));
                else resolve(value as T);
            });
            try {
                post({ dock: 1, type: background ? "background-access" : "peer-live", op, id, ...fields });
            } catch {
                requests.get(id)?.(undefined, "Home unavailable");
            }
        });
    }
    const instance = () =>
        (open ??= request<string>("present").catch((error: unknown) => {
            open = undefined;
            throw error;
        }));
    const absent = () => {
        if (open) {
            try {
                post({ dock: 1, type: "peer-live", op: "absent", id: ++sequence });
            } catch {}
        }
        open = undefined;
        for (const finish of requests.values()) finish(undefined, "Peer closed");
        if (port) port.removeEventListener("message", receive);
        else window.removeEventListener("message", receive);
        subscribed = false;
    };
    return {
        instance,
        absent,
        async present() {
            await instance();
        },
        async connect(account: string, instanceId?: string) {
            await instance();
            return request<PeerRoute>("connect", { account, instance: instanceId });
        },
        async send(account: string, data: Uint8Array, instanceId?: string, kind: LiveKind = "data", call = "") {
            await instance();
            await request<boolean>("send", { account, instance: instanceId, data, kind, call });
        },
        onMessage(f: (event: PeerEvent) => void) {
            messages.add(f);
            return () => {
                messages.delete(f);
            };
        },
        onClose(f: (event: Closed) => void) {
            closed.add(f);
            return () => {
                closed.delete(f);
            };
        },
        async status(account: string) {
            await instance();
            return request<"online" | "away" | "hidden">("status", { account });
        },
        async receipts(account: string) {
            await instance();
            return request<boolean>("receipts", { account });
        },
        background(op: "request" | "settings" | "status", reason?: string) {
            return request<string>(op, { reason }, true);
        },
    };
}
