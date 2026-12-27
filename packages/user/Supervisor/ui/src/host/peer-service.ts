import { liveChannels } from "./peer-live";
import { bool, bytes, boundedBytes, fixedBytes, list, optional, record, u8, utf8 } from "../../../../../../external/psio/js/src/types";
import { appNamePattern, isAccountName } from "../../../../../shared-ui/lib/account-form";
import { createPeerTransport, type PeerMessage, type PeerPort } from "./peer-transport";

export type Visibility = "online" | "away" | "hidden";
export type PeerAccess = { contact?: boolean; receive: boolean; presence: Visibility; receipts: boolean; notify: boolean };
export type PeerNotice = "message" | "read" | Visibility;
export type PeerHost = {
    port: PeerPort;
    listeners?: ReadonlySet<string>;
    post?(body: object): void;
    user: string;
    access(app: string, account: string): Promise<PeerAccess>;
    invoke(app: string, method: string, body: Uint8Array): Promise<Uint8Array>;
    notice(app: string, from: string, kind: PeerNotice): void;
    error?(error: unknown): void;
    unlocked?(): Promise<boolean>;
};
const OFFER = 1,
    GET = 2,
    BODY = 3,
    ACK = 4,
    ASK = 5,
    ONLINE = 6,
    AWAY = 7,
    HIDDEN = 8,
    READ = 9,
    CHUNK = 10,
    MISS = 11,
    LIVE = 12;
const maxBytes = 1_048_576;
const digest = fixedBytes(32);
const frame = record("Delivery", { kind: u8, id: digest, receipt: bool, data: boundedBytes(maxBytes + 256) });
const envelope = record("PeerPost", { id: digest, receipt: bool, data: bytes });
const next = optional(envelope);
const pending = list(utf8);
const noArguments = record("Pending", {});
const lookup = record("Next", { to: utf8, receipts: bool });
const received = record("Receive", { from: utf8, id: digest, receipt: bool, data: bytes });
const acknowledged = record("Delivered", { to: utf8, id: digest, receipt: bool });
const chunkQuery = record("Chunk", { from: utf8, cid: bytes });
const chunkResult = optional(bytes);
const cidPrefix = new Uint8Array([1, 85, 18, 32]);
const empty = new Uint8Array();
const zero = new Uint8Array(32);
const equal = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((v, i) => v === b[i]);
const verified = async (id: Uint8Array, data: Uint8Array) =>
    equal(id, new Uint8Array(await crypto.subtle.digest("SHA-256", data as Uint8Array<ArrayBuffer>)));
type Offer = { id: Uint8Array; receipt: boolean; data: Uint8Array; instance: string; sent: boolean; timer?: ReturnType<typeof setTimeout> };
const key = (app: string, other: string) => app + "/" + other;
const packet = (kind: number, id = zero as Uint8Array, receipt = false, data = empty as Uint8Array) =>
    frame.encodeChecked({ kind, id, receipt, data });
export const peerCounters = () => ({ received: 0, notified: 0, delivered: 0, reads: 0, bytes: 0, offers: 0, requests: 0 });
export function backgroundPeers(host: PeerHost) {
    const apps = new Set<string>(),
        queue = new Map<string, Offer>(),
        requests = new Map<string, { id: Uint8Array; receipt: boolean; expiry: number }>();
    const grants = new Map<string, PeerAccess>(),
        reading = new Set<string>(),
        processing = new Set<string>();
    type Download = { id: Uint8Array; finish: (bytes?: Uint8Array) => void };
    const downloads = new Map<string, Download>();
    const asked = new Map<string, number>();
    const retries = new Map<string, ReturnType<typeof setTimeout>>();
    const stats = peerCounters();
    let stopped = false,
        epoch = 0;
    const background = (app: string) => !stopped && apps.has(app);
    const listening = (app: string) => !stopped && host.listeners?.has(app) === true;
    const enabled = (app: string) => background(app) || listening(app);
    const report = (e: unknown) => host.error?.(e);
    const allowed = (app: string, other: string) => enabled(app) && grants.get(key(app, other))?.receive === true;
    async function grant(app: string, other: string) {
        const generation = epoch;
        if (!enabled(app) || !isAccountName(other)) return;
        const access = await host.access(app, other);
        if (access.receive && host.unlocked && !(await host.unlocked())) return;
        if (generation !== epoch || !enabled(app)) return;
        const k = key(app, other);
        if (!access.receive) {
            grants.delete(k);
            return;
        }
        // A failed discovery has no route. An app sampling offline accounts
        // must not exhaust the permission cache and strand the next contact.
        if (grants.size >= 128 && !grants.has(k)) {
            let stale: string | undefined;
            for (const id of grants.keys()) {
                const [service, account] = id.split("/");
                if (!transport.inUse?.(service, account) && !reading.has(id) && !queue.has(id) && !processing.has(id)) {
                    stale = id;
                    break;
                }
            }
            if (!stale) return;
            grants.delete(stale);
        }
        grants.set(k, access);
        return access;
    }
    const transport = createPeerTransport({
        port: host.port,
        user: host.user,
        allowed,
        contact: (app, other) => grants.get(key(app, other))?.contact === true,
        authorize: async (app, other) => !!(await grant(app, other)),
        onMessage: (m) => receive(m).catch(report),
        onState: ({ account, instance, connected }) => {
            if (connected || stopped) return;
            live.disconnect(account, instance);
            for (const app of apps) {
                const k = key(app, account);
                if (queue.get(k)?.instance === instance) {
                    clear(k);
                    retry(app);
                }
                requests.delete(k + "/" + instance);
                downloads.get(k + "/" + instance)?.finish();
                if (asked.delete(k)) host.notice(app, account, "hidden");
            }
        },
    });
    const live = liveChannels({
        transport,
        listening,
        background,
        grant,
        current: (app, account) => (enabled(app) ? grants.get(key(app, account)) : undefined),
        post: (body) => host.post?.(body),
        pack: (data) => packet(LIVE, zero, false, data),
    });
    function clear(k: string) {
        clearTimeout(queue.get(k)?.timer);
        queue.delete(k);
    }
    function retry(app: string) {
        if (!enabled(app) || retries.has(app)) return;
        retries.set(
            app,
            setTimeout(() => {
                retries.delete(app);
                flush(app);
            }, 30000),
        );
    }
    async function offer(app: string, to: string) {
        const k = key(app, to),
            generation = epoch;
        if (!enabled(app) || queue.has(k) || reading.has(k) || queue.size + reading.size >= 16 || !isAccountName(to)) return;
        reading.add(k);
        let job: Offer | undefined;
        try {
            const access = await grant(app, to);
            if (!access) return;
            const raw = await host.invoke(app, "peer_next", lookup.encodeChecked({ to, receipts: access.receipts }));
            if (generation !== epoch || !allowed(app, to)) return;
            if (raw.length > maxBytes + 128 || !next.validate(raw).ok) throw Error("Invalid queued post");
            const item = next.view(raw);
            if (!item) return;
            const data = item.get("data"),
                id = item.get("id"),
                receipt = item.get("receipt");
            if (!data.length || data.length > maxBytes || (receipt && !access.receipts) || !(await verified(id, data)))
                throw Error("Invalid queued digest or permission");
            if (generation !== epoch || !allowed(app, to)) return;
            const dest = await transport.connect(app, to);
            if (generation !== epoch || !allowed(app, to)) return;
            job = { id, data, receipt, instance: dest.instance, sent: false };
            queue.set(k, job);
            job.timer = setTimeout(() => {
                if (queue.get(k) === job) {
                    clear(k);
                    retry(app);
                }
            }, 30000);
            await transport.send(app, to, packet(OFFER, id, receipt), dest.instance);
            stats.offers++;
        } catch (e) {
            if (job && queue.get(k) === job) clear(k);
            if (enabled(app) && generation === epoch) {
                retry(app);
                report(e);
            }
        } finally {
            reading.delete(k);
            if (enabled(app) && generation !== epoch) flush(app);
        }
    }
    async function drain(app: string) {
        await transport.ready;
        if (!enabled(app)) return;
        const raw = await host.invoke(app, "peer_pending", noArguments.encodeChecked({}));
        if (raw.length > 16384 || !pending.validate(raw).ok) throw Error("Invalid peer list");
        for (const account of new Set(pending.view(raw))) void offer(app, account);
    }
    function flush(app: string) {
        if (enabled(app)) void drain(app).catch(report);
    }
    async function fetch(app: string, account: string, cid: Uint8Array) {
        const generation = epoch;
        if (cid.length !== 36 || !equal(cidPrefix, cid.subarray(0, 4)) || !(await grant(app, account))) return;
        const id = cid.slice(4);
        const first = await transport.connect(app, account);
        for (const { instance } of [first, ...transport.peers(account).filter((p) => p.instance !== first.instance)]) {
            if (generation !== epoch || !allowed(app, account) || downloads.size >= 16) return;
            const link = key(app, account) + "/" + instance;
            if (downloads.has(link)) continue;
            const data = await new Promise<Uint8Array | undefined>((resolve) => {
                const task: Download = {
                    id,
                    finish(result) {
                        if (downloads.get(link) !== task) return;
                        clearTimeout(timer);
                        downloads.delete(link);
                        resolve(result);
                    },
                };
                const timer = setTimeout(() => task.finish(), 5000);
                downloads.set(link, task);
                void transport.send(app, account, packet(READ, id), instance).catch(() => task.finish());
            });
            if (data && generation === epoch && allowed(app, account)) return data;
        }
    }
    async function receive({ app, from, instance, data }: PeerMessage) {
        if (!allowed(app, from) || !frame.validate(data).ok) return;
        const generation = epoch,
            message = frame.view(data),
            id = message.get("id"),
            receipt = message.get("receipt"),
            body = message.get("data"),
            kind = message.get("kind");
        if (kind === LIVE) {
            if (receipt || !equal(id, zero) || !host.post || (host.unlocked && !(await host.unlocked()))) return;
            if (generation === epoch && allowed(app, from)) await live.receive(app, from, instance, body);
            return;
        }
        if (!background(app) || body.length > maxBytes) return;
        if (kind !== BODY && kind !== CHUNK && body.length) return;
        const k = key(app, from),
            link = k + "/" + instance;
        const access = grants.get(k)!;
        const send = (op: number, content?: Uint8Array) =>
            generation === epoch && allowed(app, from) ? transport.send(app, from, packet(op, id, receipt, content), instance) : undefined;
        if (kind === READ && !receipt) {
            if (processing.has(link) || processing.size >= 32) return;
            processing.add(link);
            try {
                const cid = new Uint8Array(36);
                cid.set(cidPrefix);
                cid.set(id, 4);
                if (!(await grant(app, from)) || generation !== epoch) return;
                const raw = await host.invoke(app, "peer_chunk", chunkQuery.encodeChecked({ from, cid }));
                const value = raw.length <= maxBytes + 16 && chunkResult.validate(raw).ok ? chunkResult.view(raw) : undefined;
                return value && value.length <= maxBytes ? send(CHUNK, value) : send(MISS);
            } catch {
                return send(MISS);
            } finally {
                processing.delete(link);
            }
        }
        if ((kind === CHUNK || kind === MISS) && !receipt) {
            const query = downloads.get(link);
            if (!query || !equal(query.id, id)) return;
            if (kind === CHUNK && (await verified(id, body)) && generation === epoch && allowed(app, from)) query.finish(body);
            else query.finish();
            return;
        }
        if (kind === ASK) {
            if (!equal(id, zero) || receipt || access.presence === "hidden") return;
            if (host.unlocked && !(await host.unlocked())) return;
            return send(access.presence === "online" ? ONLINE : AWAY);
        }
        if (kind === ONLINE || kind === AWAY || kind === HIDDEN) {
            if (!equal(id, zero) || receipt || (asked.get(k) ?? 0) < performance.now()) return;
            host.notice(app, from, kind === ONLINE ? "online" : kind === AWAY ? "away" : "hidden");
            return;
        }
        if (kind === OFFER) {
            const old = requests.get(link);
            if (old && old.expiry > performance.now() && !equal(old.id, id)) return;
            requests.set(link, { id, receipt, expiry: performance.now() + 30000 });
            stats.requests++;
            return send(GET);
        }
        if (kind === BODY) {
            const request = requests.get(link);
            if (!request || !equal(id, request.id) || receipt !== request.receipt || !body.length || request.expiry < performance.now()) return;
            requests.delete(link);
            if (!(await verified(id, body)) || generation !== epoch || !allowed(app, from)) return;
            const saved = await host.invoke(app, "peer_receive", received.encodeChecked({ from, id, receipt, data: body }));
            if (!bool.validate(saved).ok || generation !== epoch || !allowed(app, from)) return;
            if (bool.view(saved)) {
                if (receipt) {
                    stats.reads++;
                    host.notice(app, from, "read");
                } else {
                    stats.received++;
                    stats.bytes += body.length;
                    if (access.notify) {
                        stats.notified++;
                        host.notice(app, from, "message");
                    }
                }
            }
            return send(ACK);
        }
        const job = queue.get(k);
        if (!job || job.instance !== instance || job.receipt !== receipt || !equal(job.id, id)) return;
        if (kind === GET && !job.sent) {
            const current = await grant(app, from);
            if (!current || queue.get(k) !== job || job.sent || (receipt && !current.receipts)) return;
            job.sent = true;
            return send(BODY, job.data);
        }
        if (kind === ACK && job.sent && !processing.has(k)) {
            processing.add(k);
            try {
                await host.invoke(app, "peer_delivered", acknowledged.encodeChecked({ to: from, id, receipt }));
                if (queue.get(k) !== job) return;
                clear(k);
                stats.delivered++;
                flush(app);
            } finally {
                processing.delete(k);
            }
        }
    }
    return {
        ready: transport.ready,
        instance: () => host.port.instance(),
        live,
        detach(app: string) {
            if (!background(app)) {
                for (const k of grants.keys()) if (k.startsWith(app + "/")) grants.delete(k);
                live.refresh();
                transport.refresh();
            }
        },
        update(names: string[]) {
            if (stopped) return;
            ++epoch;
            apps.clear();
            for (const name of names) if (appNamePattern.test(name) && apps.size < 64) apps.add(name);
            const before = Array.from(grants.keys()).filter((k) => {
                const [app, other] = k.split("/");
                return listening(app) && (transport.inUse?.(app, other) ?? true);
            });
            grants.clear();
            requests.clear();
            for (const download of downloads.values()) download.finish();
            for (const k of queue.keys()) clear(k);
            for (const [app, timer] of retries)
                if (!enabled(app)) {
                    clearTimeout(timer);
                    retries.delete(app);
                }
            const generation = epoch;
            const done = () => {
                if (generation === epoch) {
                    live.refresh();
                    transport.refresh();
                    for (const app of apps) flush(app);
                }
            };
            if (!before.length) done();
            else
                void Promise.all(
                    before.map((k) => {
                        const [app, peer] = k.split("/");
                        return grant(app, peer).catch(report);
                    }),
                ).then(done);
        },
        async status(app: string, account: string) {
            if (!(await grant(app, account))) return;
            asked.set(key(app, account), performance.now() + 15000);
            await transport.send(app, account, packet(ASK));
        },
        flush,
        fetch,
        stats,
        close() {
            live.close();
            stopped = true;
            ++epoch;
            for (const k of queue.keys()) clear(k);
            for (const timer of retries.values()) clearTimeout(timer);
            for (const download of downloads.values()) download.finish();
            retries.clear();
            grants.clear();
            requests.clear();
            asked.clear();
            apps.clear();
            transport.close();
        },
    };
}
