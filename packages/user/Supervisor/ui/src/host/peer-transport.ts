import { boundedBytes, boundedUtf8, record, u8, u32 } from "../../../../../../external/psio/js/src/types";
import { appNamePattern, isAccountName } from "../../../../../shared-ui/lib/account-form";
import { MessageEnvelope, MessageSchema } from "../../../../Home/ui/src/peer-schema-codec";

type Introduction = { from: string; instance: string; data: Uint8Array };
export interface PeerPort {
    present(): Promise<void>;
    instance(): Promise<string>;
    onMessage(handler: (message: Introduction) => void): () => void;
    send(account: string, bytes: Uint8Array, instance?: string): Promise<void>;
    absent?(): void;
}
export type PeerAddress = { account: string; instance: string };
export type PeerMessage = Introduction & { app: string };
export type PeerTransportOptions = {
    port: PeerPort;
    user: string;
    allowed(app: string, account: string): boolean;
    contact?(app: string, account: string): boolean;
    authorize?(app: string, account: string): Promise<boolean>;
    onMessage(message: PeerMessage): void | Promise<void>;
    onState?(state: PeerAddress & { connected: boolean }): void;
    iceServers?: RTCIceServer[];
};
export type PeerTransport = {
    ready: Promise<void>;
    connect(app: string, account: string, instance?: string): Promise<PeerAddress>;
    send(app: string, account: string, bytes: Uint8Array, instance?: string): Promise<void>;
    peers(account?: string): PeerAddress[];
    inUse?(app: string, account: string): boolean;
    binding?(app: string, account: string, instance: string): { local: Uint8Array; remote: Uint8Array } | undefined;
    refresh(): void;
    close(): void;
};

const label = "supervisor",
    method = "transport";
const MAX_BYTES = 2 * 1024 * 1024,
    FRAME = 16384,
    PAYLOAD = FRAME - 64;
const MAX_PEERS = 12,
    PUBLIC_LINKS = MAX_PEERS - 4,
    IDLE_MS = 120_000,
    MAX_PER_ACCOUNT = 4,
    MAX_TASKS = 32,
    MAX_QUEUED = MAX_BYTES * 4;
const DEADLINE = 15000,
    HANDSHAKE = 10000;
const INSTANCE = /^[a-f0-9]{16}$/;
const HELLO = 1,
    READY = 2,
    OFFER = 3,
    ANSWER = 4;
const BEGIN = 1,
    ACCEPT = 2,
    PIECE = 3,
    RECEIVED = 4;
const Signal = record("PeerSignal", { kind: u8, app: boundedUtf8(24), session: u32, sdp: boundedUtf8(3800) });
const Packet = record("PeerPacket", {
    app: boundedUtf8(24),
    kind: u8,
    id: u32,
    total: u32,
    offset: u32,
    data: boundedBytes(PAYLOAD),
});
const empty = new Uint8Array();
const nonce = () => crypto.getRandomValues(new Uint32Array(1))[0] || 1;
const unavailable = () => Error("Peer unavailable");

export const peerTransportSchema = () =>
    MessageSchema.encodeChecked({
        app: label,
        version: 1,
        messages: [{ name: method, sealed: false, inside: "", schema: Signal.schema.encode() }],
        calls: [],
    });

function signal(kind: number, app: string, session: number, sdp = "") {
    return MessageEnvelope.encodeChecked({
        app: label,
        type: method,
        version: 1,
        sealed: false,
        id: null,
        body: Signal.encodeChecked({ kind, app, session, sdp }),
    });
}

function readSignal(data: Uint8Array) {
    if (data.length > 4096 || !MessageEnvelope.validate(data).ok) return;
    const frame = MessageEnvelope.view(data);
    if (
        frame.get("app") !== label ||
        frame.get("type") !== method ||
        frame.get("version") !== 1 ||
        frame.get("sealed") ||
        frame.get("id") != null
    )
        return;
    const body = frame.get("body");
    if (!Signal.validate(body).ok) return;
    const s = Signal.view(body);
    const app = s.get("app"),
        session = s.get("session"),
        kind = s.get("kind"),
        sdp = s.get("sdp");
    if (!session || !appNamePattern.test(app) || kind < HELLO || kind > ANSWER) return;
    if (kind < OFFER ? !!sdp : !sdp.startsWith("v=0") || !/^m=application /m.test(sdp) || /^m=(?!application )/m.test(sdp)) return;
    return { kind, app, session, sdp };
}

async function describe(pc: RTCPeerConnection, offer: boolean) {
    await pc.setLocalDescription(await (offer ? pc.createOffer() : pc.createAnswer()));
    if (pc.iceGatheringState !== "complete") {
        await new Promise<void>((resolve) => {
            const done = () => {
                clearTimeout(timer);
                pc.onicegatheringstatechange = null;
                resolve();
            };
            const timer = setTimeout(done, 1800);
            pc.onicegatheringstatechange = () => {
                if (pc.iceGatheringState === "complete") done();
            };
        });
    }
    if (!pc.localDescription?.sdp) throw unavailable();
    return pc.localDescription.sdp;
}

type Discovery = {
    app: string;
    account: string;
    instance?: string;
    session: number;
    result: Promise<Link>;
    finish(link?: Link): void;
};
type Outgoing = {
    app: string;
    data: Uint8Array;
    offset: number;
    granted: boolean;
    finish(ok: boolean): void;
};
type Incoming = {
    app: string;
    data?: Uint8Array;
    offset: number;
    finish(): void;
};
type Link = PeerAddress & {
    app: string;
    session: number;
    pc: RTCPeerConnection;
    channel: RTCDataChannel;
    active: boolean;
    touched: number;
    handlers: number;
    apps: Set<string>;
    outgoing: Map<number, Outgoing>;
    incoming: Map<number, Incoming>;
    drop(): void;
};

export function createPeerTransport({
    port,
    user,
    allowed,
    contact,
    authorize,
    onMessage,
    onState,
    iceServers = [],
}: PeerTransportOptions): PeerTransport {
    const links = new Map<string, Link>();
    const pending = new Map<string, Discovery>();
    const offered = new Map<string, { session: number; app: string; until: number }>();
    let local = "",
        closed = false,
        version = 0,
        nextId = nonce();
    let receiving = 0,
        sending = 0,
        queued = 0,
        deciding = 0,
        activeHandlers = 0,
        handlerBytes = 0;
    const can = (app: string, account: string) =>
        !closed && typeof app === "string" && appNamePattern.test(app) && isAccountName(account) && allowed(app, account);
    const priority = (app: string, account: string) => account === user || contact?.(app, account) === true;
    const reserved = (link: Link) => Array.from(link.apps).some((app) => can(app, link.account) && priority(app, link.account));
    const busy = (link: Link) => !link.active || link.incoming.size || link.outgoing.size || link.handlers || link.channel.bufferedAmount;
    // This is a pool of physical links, shared across all apps. Count both
    // established and negotiating connections. Never grant receive authority here.
    function admission(app: string, account: string, localDemand: boolean): true | Link | false {
        let external = 0,
            same = 0;
        let idle: Link | undefined;
        for (const link of links.values()) {
            if (link.account === account && ++same >= MAX_PER_ACCOUNT) return false;
            if (reserved(link)) continue;
            ++external;
            if (!busy(link) && (!idle || link.touched < idle.touched)) idle = link;
        }
        const known = priority(app, account);
        if (links.size < MAX_PEERS && (known || external < PUBLIC_LINKS)) return true;
        // No periodic timer. Reclaim on demand, and never let an unsolicited
        // public invitation displace another route.
        if ((known || localDemand) && idle && performance.now() - idle.touched >= IDLE_MS) return idle;
        return false;
    }
    async function permit(app: string, account: string) {
        if (!authorize) return can(app, account);
        if (closed || deciding >= MAX_TASKS) return false;
        const before = version;
        ++deciding;
        try {
            return (await authorize(app, account)) && before === version && can(app, account);
        } finally {
            --deciding;
        }
    }
    const current = (link: Link) => !closed && links.get(link.account + "/" + link.instance) === link;
    const address = ({ account, instance }: PeerAddress) => ({ account, instance });
    const matches = (link: Link, account: string, instance?: string) => link.account === account && (!instance || link.instance === instance);
    const announce = (link: Link) => {
        if (link.active && !Array.from(link.apps).some((app) => can(app, link.account))) return;
        try {
            onState?.({ ...address(link), connected: link.active });
        } catch {
            return;
        }
    };
    const write = (link: Link, app: string, kind: number, id: number, total = 0, offset = 0, data: Uint8Array = empty) => {
        if (!current(link) || !can(app, link.account) || link.channel.readyState !== "open" || link.channel.bufferedAmount > 512 * 1024)
            throw unavailable();
        const frame = Packet.encodeChecked({ app, kind, id, total, offset, data });
        link.channel.send(frame as Uint8Array<ArrayBuffer>);
        link.touched = performance.now();
    };
    function flush(link: Link) {
        try {
            // Each ready stream gets one fragment before the next rotation.
            while (current(link) && link.channel.bufferedAmount < 128 * 1024) {
                let found = false;
                for (const [id, job] of link.outgoing) {
                    if (!job.granted || job.offset === job.data.length) continue;
                    if (!can(job.app, link.account)) {
                        job.finish(false);
                        continue;
                    }
                    found = true;
                    const part = job.data.subarray(job.offset, job.offset + PAYLOAD);
                    write(link, job.app, PIECE, id, job.data.length, job.offset, part);
                    job.offset += part.length;
                    link.outgoing.delete(id);
                    link.outgoing.set(id, job);
                    break;
                }
                if (!found) break;
            }
        } catch {
            link.drop();
        }
    }
    function deliver(link: Link, app: string, id: number, job: Incoming, data: Uint8Array) {
        if (!current(link) || !can(app, link.account) || link.incoming.get(id) !== job) return job.finish();
        if (activeHandlers >= MAX_TASKS || handlerBytes + data.length > MAX_QUEUED) return job.finish();
        write(link, app, RECEIVED, id);
        job.finish();
        ++activeHandlers;
        ++link.handlers;
        handlerBytes += data.length;
        void (async () => {
            try {
                await onMessage({ app, from: link.account, instance: link.instance, data });
            } finally {
                --activeHandlers;
                --link.handlers;
                handlerBytes -= data.length;
            }
        })().catch(() => {});
    }
    function accept(link: Link, app: string, id: number, total: number) {
        if (link.incoming.has(id) || link.incoming.size >= MAX_TASKS || receiving + total > MAX_QUEUED) return link.drop();
        const job: Incoming = {
            app,
            offset: 0,
            finish() {
                if (link.incoming.get(id) !== job) return;
                clearTimeout(timer);
                receiving -= total;
                link.incoming.delete(id);
            },
        };
        receiving += total;
        link.incoming.set(id, job);
        const timer = setTimeout(job.finish, DEADLINE);
        void (async () => {
            const ok = link.apps.has(app) ? can(app, link.account) : await permit(app, link.account);
            if (!ok || !current(link) || link.incoming.get(id) !== job || !can(app, link.account)) return job.finish();
            if (link.apps.size >= MAX_TASKS && !link.apps.has(app)) return job.finish();
            link.apps.add(app);
            if (!total) return deliver(link, app, id, job, empty);
            job.data = new Uint8Array(total);
            write(link, app, ACCEPT, id);
        })().catch(job.finish);
    }
    function consume(link: Link, raw: unknown) {
        if (!current(link)) return;
        if (!(raw instanceof ArrayBuffer) || raw.byteLength > FRAME) return link.drop();
        const bytes = new Uint8Array(raw);
        if (!Packet.validate(bytes).ok) return link.drop();
        const packet = Packet.view(bytes);
        const app = packet.get("app"),
            id = packet.get("id"),
            kind = packet.get("kind");
        const offset = packet.get("offset"),
            total = packet.get("total"),
            data = packet.get("data");
        if (!id || !appNamePattern.test(app) || total > MAX_BYTES) return link.drop();
        if (kind === PIECE) {
            const job = link.incoming.get(id);
            if (!job) return;
            if (
                !job.data ||
                job.app !== app ||
                job.offset !== offset ||
                total !== job.data.length ||
                !data.length ||
                data.length !== Math.min(PAYLOAD, total - offset)
            )
                return link.drop();
            if (!can(app, link.account)) return job.finish();
            job.data.set(data, offset);
            job.offset += data.length;
            if (job.offset === total) deliver(link, app, id, job, job.data);
            return;
        }
        if (data.length || offset) return link.drop();
        if (kind === BEGIN) return accept(link, app, id, total);
        if (total || (kind !== ACCEPT && kind !== RECEIVED)) return link.drop();
        const job = link.outgoing.get(id);
        if (!job) return;
        if (job.app !== app) return link.drop();
        if (!can(app, link.account)) return job.finish(false);
        if (!link.apps.has(app) && link.apps.size >= MAX_TASKS) return job.finish(false);
        link.apps.add(app);
        if (kind === ACCEPT && !job.granted && job.data.length) {
            job.granted = true;
            flush(link);
        } else if (kind === RECEIVED && job.offset === job.data.length) job.finish(true);
        else link.drop();
    }
    async function make(account: string, instance: string, app: string, session: number, offer?: string) {
        const key = account + "/" + instance;
        if (!can(app, account) || links.has(key)) return;
        const localDemand = Array.from(pending.values()).some(
            (q) => q.app === app && q.account === account && (!q.instance || q.instance === instance),
        );
        const slot = admission(app, account, localDemand);
        if (!slot) return;
        if (slot !== true) slot.drop();
        const pc = new RTCPeerConnection({ iceServers });
        let channel: RTCDataChannel;
        try {
            channel = pc.createDataChannel("psibase-apps-v1", { negotiated: true, id: 0, ordered: true });
        } catch (e) {
            pc.close();
            throw e;
        }
        channel.binaryType = "arraybuffer";
        channel.bufferedAmountLowThreshold = 48 * 1024;
        const link: Link = {
            app,
            account,
            instance,
            session,
            pc,
            channel,
            active: false,
            touched: performance.now(),
            handlers: 0,
            apps: new Set([app]),
            incoming: new Map(),
            outgoing: new Map(),
            drop() {
                if (links.get(key) !== link) return;
                links.delete(key);
                clearTimeout(timer);
                for (const job of link.incoming.values()) job.finish();
                for (const job of link.outgoing.values()) job.finish(false);
                channel.close();
                pc.close();
                if (link.active) {
                    link.active = false;
                    announce(link);
                }
            },
        };
        links.set(key, link);
        const timer = setTimeout(link.drop, HANDSHAKE);
        channel.onopen = () => {
            if (!current(link) || !can(app, account)) return link.drop();
            clearTimeout(timer);
            link.active = true;
            link.touched = performance.now();
            for (const query of pending.values()) {
                if (matches(link, query.account, query.instance) && can(query.app, account)) query.finish(link);
            }
            announce(link);
        };
        channel.onclose = channel.onerror = link.drop;
        channel.onbufferedamountlow = () => flush(link);
        channel.onmessage = (event) => {
            try {
                consume(link, event.data);
            } catch {
                link.drop();
            }
        };
        pc.onconnectionstatechange = () => {
            if (pc.connectionState === "failed" || pc.connectionState === "closed") link.drop();
        };
        try {
            if (offer) await pc.setRemoteDescription({ type: "offer", sdp: offer });
            const sdp = await describe(pc, !offer);
            if (!current(link) || !can(app, account)) return link.drop();
            await port.send(account, signal(offer ? ANSWER : OFFER, app, session, sdp), instance);
        } catch {
            link.drop();
        }
    }
    async function receive({ from, instance, data }: Introduction) {
        if (closed || !local || !isAccountName(from) || !INSTANCE.test(instance) || (from === user && local === instance)) return;
        const frame = readSignal(data);
        if (!frame) return;
        const { kind, app, session, sdp } = frame;
        const key = from + "/" + instance;
        const first = user + "/" + local < key;
        const existing = links.get(key);
        if (existing) {
            if (
                first &&
                kind === ANSWER &&
                app === existing.app &&
                session === existing.session &&
                existing.pc.signalingState === "have-local-offer" &&
                can(app, from)
            )
                await existing.pc.setRemoteDescription({ type: "answer", sdp }).catch(existing.drop);
            return;
        }
        const ours = Array.from(pending.values()).some(
            (q) => q.account === from && q.app === app && q.session === session && (!q.instance || q.instance === instance),
        );
        if (kind === HELLO) {
            if (!(await permit(app, from)) || links.has(key) || !can(app, from)) return;
            if (first) return make(from, instance, app, session);
            if (!admission(app, from, ours)) return;
            const now = performance.now();
            for (const [id, wait] of offered) if (wait.until <= now) offered.delete(id);
            if (offered.size >= MAX_TASKS) return;
            offered.set(key, { session, app, until: now + HANDSHAKE });
            await port.send(from, signal(READY, app, session), instance);
        } else if (kind === READY && first && ours) {
            await make(from, instance, app, session);
        } else if (kind === OFFER && !first) {
            const wait = offered.get(key);
            if (!ours && !(wait?.session === session && wait.app === app && performance.now() < wait.until)) return;
            offered.delete(key);
            await make(from, instance, app, session, sdp);
        }
    }
    const off = port.onMessage((msg) => {
        void receive(msg).catch(() => {});
    });
    let cancelReady: (() => void) | undefined;
    function close() {
        if (closed) return;
        closed = true;
        cancelReady?.();
        off();
        refresh();
        port.absent?.();
    }
    const ready = new Promise<void>((resolve, reject) => {
        const cancel = () => {
            if (!cancelReady) return;
            cancelReady = undefined;
            clearTimeout(timer);
            reject(unavailable());
            close();
        };
        const timer = setTimeout(cancel, DEADLINE);
        cancelReady = cancel;
        void (async () => {
            if (!isAccountName(user) || typeof RTCPeerConnection !== "function") return cancel();
            await port.present();
            if (closed) return;
            const id = await port.instance();
            if (closed || !INSTANCE.test(id)) return cancel();
            local = id;
            cancelReady = undefined;
            clearTimeout(timer);
            resolve();
        })().catch(cancel);
    });
    function fingerprint(description: RTCSessionDescription | null) {
        const match = description?.sdp.match(/^a=fingerprint:sha-256 ((?:[0-9a-f]{2}:){31}[0-9a-f]{2})\r?$/im);
        if (!match) throw unavailable();
        return Uint8Array.from(match[1].split(":"), (v) => Number.parseInt(v, 16));
    }
    function refresh() {
        ++version;
        for (const query of pending.values()) if (!can(query.app, query.account)) query.finish();
        for (const [key, wait] of offered) if (!can(wait.app, key.split("/")[0])) offered.delete(key);
        for (const link of links.values()) {
            for (const app of link.apps) if (!can(app, link.account)) link.apps.delete(app);
            for (const job of link.incoming.values()) if (!can(job.app, link.account)) job.finish();
            for (const job of link.outgoing.values()) if (!can(job.app, link.account)) job.finish(false);
            if (!link.apps.size) link.drop();
        }
        // A contact removal can demote a still-authorized route. Reclaim
        // surplus public links, preferring idle ones in least-recently-used order.
        const external = Array.from(links.values()).filter((link) => !reserved(link));
        if (external.length > PUBLIC_LINKS) {
            external.sort((a, b) => Number(!!busy(a)) - Number(!!busy(b)) || a.touched - b.touched);
            for (const link of external.slice(0, external.length - PUBLIC_LINKS)) link.drop();
        }
    }
    function find(app: string, account: string, instance?: string): Promise<Link> {
        if (!can(app, account) || (instance !== undefined && (!INSTANCE.test(instance) || (account === user && instance === local))))
            throw unavailable();
        const found = Array.from(links.values()).find((l) => l.active && matches(l, account, instance));
        if (found) {
            if (!found.apps.has(app) && found.apps.size >= MAX_TASKS) throw unavailable();
            found.apps.add(app);
            found.touched = performance.now();
            return Promise.resolve(found);
        }
        const key = [app, account, instance].join("/");
        const old = pending.get(key);
        if (old) return old.result;
        if (pending.size >= MAX_TASKS) throw unavailable();
        if (!admission(app, account, true) && !Array.from(links.values()).some((l) => matches(l, account, instance))) throw unavailable();
        const session = nonce();
        let finish!: (link?: Link) => void;
        const result = new Promise<Link>((resolve, reject) => {
            finish = (link) => {
                if (!pending.delete(key)) return;
                clearTimeout(timer);
                clearTimeout(retry);
                if (link) resolve(link);
                else reject(unavailable());
            };
        });
        pending.set(key, { app, account, instance, session, result, finish });
        const discover = () => {
            if (pending.get(key)?.result === result && can(app, account))
                void port.send(account, signal(HELLO, app, session), instance).catch(() => {});
        };
        const timer = setTimeout(finish, DEADLINE);
        const retry = setTimeout(discover, 4000);
        discover();
        return result;
    }
    return {
        ready,
        inUse(app, account) {
            for (const link of links.values()) if (link.account === account && link.apps.has(app)) return true;
            for (const query of pending.values()) if (query.app === app && query.account === account) return true;
            for (const [id, wait] of offered)
                if (wait.app === app && id.startsWith(account + "/") && wait.until > performance.now()) return true;
            return false;
        },
        peers(account) {
            return Array.from(links.values())
                .filter((l) => l.active && (!account || account === l.account) && Array.from(l.apps).some((app) => can(app, l.account)))
                .map(address);
        },
        binding(app, account, instance) {
            const link = links.get(account + "/" + instance);
            if (!link?.active || !current(link) || !can(app, account)) return;
            return { local: fingerprint(link.pc.localDescription), remote: fingerprint(link.pc.remoteDescription) };
        },
        async connect(app, account, instance) {
            await ready;
            const link = await find(app, account, instance);
            if (!current(link) || !can(app, account)) throw unavailable();
            return address(link);
        },
        async send(app, account, bytes, instance) {
            if (
                !(bytes instanceof Uint8Array) ||
                bytes.length > MAX_BYTES ||
                sending + bytes.length > MAX_QUEUED ||
                queued >= MAX_TASKS ||
                !can(app, account)
            )
                throw unavailable();
            const data = new Uint8Array(bytes);
            sending += data.length;
            ++queued;
            try {
                await ready;
                const link = await find(app, account, instance);
                if (!current(link) || !can(app, account)) throw unavailable();
                await new Promise<void>((resolve, reject) => {
                    const id = (nextId = (nextId + 1) >>> 0 || 1);
                    const job: Outgoing = {
                        app,
                        data,
                        offset: 0,
                        granted: false,
                        finish(ok) {
                            if (!link.outgoing.delete(id)) return;
                            clearTimeout(timer);
                            if (ok) resolve();
                            else reject(unavailable());
                        },
                    };
                    link.outgoing.set(id, job);
                    const timer = setTimeout(() => job.finish(false), DEADLINE);
                    try {
                        write(link, app, BEGIN, id, data.length);
                    } catch {
                        job.finish(false);
                    }
                });
            } finally {
                --queued;
                sending -= data.length;
            }
        },
        refresh,
        close,
    };
}
