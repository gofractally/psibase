// Test provider for PsiDE and clpsi. The parent owns test credentials and
// authenticated introductions. Each device's separate worker owns its tables.
// No path from one worker to another except through the real device link.
import { deviceLink, type Intro, type Progress, type Replica, type Seal } from "../src/host/device-link";
import { sharedTables, validateSharedRow } from "../src/host/device-policy";
import { createSharedTables, type SharedTableOptions } from "../src/host/shared-sync";

type Wire = { id: number; kind: "open" | "close" | "data" | "progress" | "sent"; data?: Uint8Array; progress?: Progress };
function proxy(port: MessagePort): Replica {
    let next = 0;
    const listeners = new Map<number, (m: Wire) => void>();
    port.onmessage = ({ data: m }: { data: Wire }) => listeners.get(m.id)?.(m);
    return {
        connect(send, progress) {
            const id = ++next;
            function close() {
                listeners.delete(id);
                port.postMessage({ id, kind: "close" });
            }
            listeners.set(id, (m) => {
                if (m.kind === "progress") progress(m.progress!);
                if (m.kind === "data") void send(m.data!).then(() => port.postMessage({ id, kind: "sent" }), close);
            });
            port.postMessage({ id, kind: "open" });
            return {
                close,
                async receive(data) {
                    port.postMessage({ id, kind: "data", data });
                },
            };
        },
    };
}

export async function createDeviceClient({
    user,
    chain,
    backend,
    onChange,
    port,
}: Pick<SharedTableOptions, "user" | "chain" | "backend"> & { onChange: SharedTableOptions["changed"]; port: MessagePort }) {
    const store = createSharedTables({
        user,
        chain,
        backend,
        shared: sharedTables,
        validate: validateSharedRow,
        changed: onChange,
    });
    const links = new Map<number, { session: ReturnType<typeof store.connect>; waiting: (() => void)[] }>();
    port.onmessage = ({ data: m }: { data: Wire }) => {
        const { kind, id, data } = m;
        if (kind === "open") {
            const waiting: (() => void)[] = [];
            const session = store.connect(
                (bytes) =>
                    new Promise<void>((done) => {
                        waiting.push(done);
                        port.postMessage({ id, kind: "data", data: bytes });
                    }),
                (progress) => port.postMessage({ id, kind: "progress", progress }),
            );
            links.set(id, { session, waiting });
            return;
        }
        const link = links.get(id);
        if (!link) return;
        if (kind === "data") void link.session.receive(data!).catch(() => port.postMessage({ id, kind: "progress", progress: "error" }));
        if (kind === "sent") link.waiting.shift()?.();
        if (kind === "close") {
            links.delete(id);
            link.session.close();
            for (const done of link.waiting) done();
        }
    };
    return {
        tables: store.tables,
        close() {
            store.close();
            port.close();
        },
    };
}

type Setup = {
    devices: Record<string, string>;
    openIntro(alias: string, receive: (instance: string, data: Uint8Array) => void): Promise<Intro>;
};
export async function createDeviceLab({ devices, openIntro }: Setup) {
    // A per-run, nonextractable test key for each account replaces the live
    // passkey-derived Vault. No production key material in an IDE scenario.
    const accounts = new Map<string, Seal>();
    for (const account of new Set(Object.values(devices))) {
        const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
        accounts.set(account, async (op, bytes) => {
            if (op === "open")
                return new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: bytes.slice(0, 12) }, key, bytes.slice(12)));
            const iv = crypto.getRandomValues(new Uint8Array(12));
            const encrypted = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, bytes.slice()));
            const result = new Uint8Array(12 + encrypted.length);
            result.set(iv);
            result.set(encrypted, 12);
            return result;
        });
    }
    const clients = new Map<string, { link: ReturnType<typeof deviceLink>; port: MessagePort }>();
    return {
        bind(alias: string, port: MessagePort) {
            const key = accounts.get(devices[alias]);
            if (!key || clients.has(alias)) throw Error("Invalid test device");
            const link = deviceLink(
                (receive) => openIntro(alias, receive),
                key,
                proxy(port),
                () => {},
            );
            clients.set(alias, { link, port });
            void link.online(true);
        },
        online: (alias: string, value: boolean) => clients.get(alias)!.link.online(value),
        status: (alias: string) => clients.get(alias)!.link.status(),
        close() {
            for (const { link, port } of clients.values()) {
                link.close();
                port.close();
            }
            clients.clear();
            accounts.clear();
        },
    };
}

import { list as peerList, utf8 as peerName } from "../../../../../external/psio/js/src/types";
import { peerCounters, type PeerHost } from "../src/host/peer-service";
import { peerSession } from "../src/host/peer-session";
import { mentionGroups, mentionKey } from "../../../Home/ui/src/mention-groups";
import { access, defaults, backgroundApps } from "../../../Home/ui/src/peer-privacy";

export function createBackgroundClient(
    config: Pick<PeerHost, "port" | "invoke" | "user" | "error"> & {
        app: string;
        enabled: boolean;
        receipts: boolean;
        muted: boolean;
        away?: boolean;
        hidden?: boolean;
        live?: MessagePort;
        contacts: string[];
        blocked: string[];
    },
) {
    const { user, app } = config,
        chain = "test";
    const state = defaults();
    state.apps.set(app, { decision: config.enabled ? "allowed" : "denied", reason: "Test", notify: !config.muted });
    state.away = !!config.away;
    if (config.hidden) state.presence = "nobody";
    let retained = false, shown = true, allowed = config.enabled;
    const accessStatus = (id: number) => config.live?.postMessage({
        dock: 1, type: "background-access-reply", id, status: allowed ? "allowed" : "denied", retained,
    });
    const counts = {
        mentions: 0, mentionNotices: 0, mentionAlerts: 0,
        rings: 0, events: 0, receipts: 0, invites: 0, messages: 0, signals: 0,
    };
    // Use Home's real batching and replacement identity. Only the OS sink
    // is simulated, privately for this client. No content crosses the fixture.
    const notices = new Map<Uint8Array, number>();
    const groups = mentionGroups(({ group, count, quiet }) => {
        if (!count) {
            notices.delete(group);
            return;
        }
        if (!notices.has(group)) counts.mentionNotices++;
        if (!quiet) counts.mentionAlerts++;
        notices.set(group, count);
    });
    state.receipts = config.receipts ? "contacts" : "nobody";
    for (const name of config.blocked) state.people.set(name, { blocked: true });
    const service = peerSession({
        chain,
        user,
        open: () => config.port,
        // A foreground-only fixture advertises no plugin outbox. It cannot supply
        // a driver function in the privileged session.
        invoke: (target, method, data) =>
            config.live && method === "peer_pending"
                ? Promise.resolve(peerList(peerName).encodeChecked([]))
                : config.invoke(target, method, data),
        error: config.error,
        post(event) {
            const m = event as Record<string, unknown>;
            if (m.op === "ring" && !service.attached(app)) counts.rings++;
            if (m.op === "live-event") {
                const e = m.event as { kind?: string };
                if (!("reset" in e)) counts.events++;
                if (e.kind === "receipt") counts.receipts++;
                if (e.kind === "invite") counts.invites++;
                if (e.kind === "message") counts.messages++;
                if (e.kind === "signal") counts.signals++;
                config.live?.postMessage({ dock: 1, type: "peer-live-event", event: e });
            }
            if (m.op === "live-result")
                config.live?.postMessage({ dock: 1, type: "peer-live-result", id: m.id, value: m.value, error: m.error });
            if (m.op === "chain") service.command({ op: "apps", user, chain, apps: backgroundApps(state, [app]) });
            else if (m.op === "access" && m.app === app && typeof m.account === "string") {
                const contact = user === m.account || config.contacts.includes(m.account);
                const rights = access(state, app, m.account, contact, user === m.account);
                const value = rights.receive ? { ...rights, contact } : rights;
                service.command({ op: "answer", id: m.id, user, chain, value });
            }
        },
    });
    if (config.live)
        config.live.onmessage = ({ data: m }) => {
            if (!m || m.dock !== 1 || !Number.isSafeInteger(m.id)) return;
            if (m.type === "background-access") {
                if (m.op === "request" && m.retain === true && shown && allowed && typeof m.reason === "string" && m.reason.trim())
                    retained = true;
                if (m.op === "release") {
                    retained = false;
                    groups.drop(app);
                }
                if (retained && allowed && mentionKey(m.group)) {
                    if (m.op === "mention-clear" && (m.account === undefined || typeof m.account === "string"))
                        groups.clear(app, m.group, m.account);
                    if (m.op === "mention" && !shown && typeof m.account === "string" && m.account !== user) {
                        const rights = access(state, app, m.account, config.contacts.includes(m.account), false);
                        if (rights.receive && rights.notify) {
                            counts.mentions++;
                            groups.add(app, m.group, m.account);
                        }
                    }
                }
                accessStatus(m.id);
            } else if (m.type === "peer-live") {
                service.command({
                    op: "live",
                    app,
                    user,
                    chain,
                    id: m.id,
                    action: m.op,
                    instance: m.instance,
                    account: m.account,
                    kind: m.kind,
                    call: m.call,
                    data: m.data,
                });
            }
        };
    return {
        start() {
            service.start();
            service.active(true);
        },
        online: service.active,
        shown(value: boolean) {
            shown = value;
            config.live?.postMessage({ dock: 1, type: "visibility", visible: shown });
        },
        backgroundAllowed(value: boolean) {
            allowed = value;
            if (!allowed) {
                retained = false;
                groups.drop(app);
            }
            state.apps.set(app, { decision: allowed ? "allowed" : "denied", reason: "Test", notify: !config.muted });
            service.command({ op: "apps", user, chain, apps: backgroundApps(state, [app]) });
            accessStatus(0);
        },
        flush() {
            service.command({ op: "flush", user, chain, app });
        },
        get attached() {
            return service.attached(app);
        },
        get stats() {
            return {
                ...(service.stats ?? peerCounters()), ...counts, retained: Number(retained),
                activeNotices: notices.size,
                noticeCount: [...notices.values()].reduce((sum, count) => sum + count, 0),
            };
        },
        close() {
            groups.drop();
            service.close();
        },
    };
}
export { peerTransportSchema } from "../src/host/peer-transport";
