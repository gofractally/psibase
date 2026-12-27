import { appNamePattern, isAccountName } from "../../../../../shared-ui/lib/account-form";
import { backgroundPeers, type PeerAccess, type PeerHost } from "./peer-service";
import { type PeerPort } from "./peer-transport";
type SessionHost = Pick<PeerHost, "invoke" | "user" | "error" | "unlocked"> & {
    chain: string;
    open(lost: () => void): PeerPort;
    post(event: object): void;
};

export function peerSession(opts: SessionHost) {
    const { user, chain } = opts;
    let running: ReturnType<typeof backgroundPeers> | undefined,
        stopped = false,
        unlocked = false,
        apps: string[] = [];
    const listeners = new Set<string>(),
        registered = new Set<string>();
    const waiting = new Set<() => void>();
    const wake = () => {
        for (const resolve of waiting) resolve();
    };
    let retry: ReturnType<typeof setTimeout> | undefined,
        last = 0;
    const access = new Map<number, (value?: PeerAccess) => void>();
    const post = (body: object) => {
        if (!stopped) opts.post({ user, chain, ...body });
    };
    function stop() {
        clearTimeout(retry);
        retry = undefined;
        running?.close();
        running = undefined;
        for (const done of access.values()) done();
    }
    function open(refresh = true) {
        if (stopped || !unlocked || !(apps.length || listeners.size) || typeof RTCPeerConnection !== "function") return;
        if (running) {
            if (refresh) running.update(apps);
            return;
        }
        clearTimeout(retry);
        const lost = () => {
            if (running !== session) return;
            stop();
            if (!stopped && unlocked && (apps.length || listeners.size)) retry = setTimeout(() => open(), 2000);
        };
        const session = backgroundPeers({
            user,
            listeners,
            post,
            port: opts.open(lost),
            error: opts.error,
            unlocked: opts.unlocked,
            async invoke(app, method, body) {
                if (opts.unlocked && !(await opts.unlocked())) throw Error("Vault locked");
                if (session !== running || !apps.includes(app)) throw Error("Inactive peer session");
                return opts.invoke(app, method, body);
            },
            access(app, account) {
                return new Promise((resolve, reject) => {
                    if (access.size >= 64 || (!apps.includes(app) && !listeners.has(app))) return reject(Error("No background access"));
                    const id = ++last;
                    const timer = setTimeout(() => access.get(id)?.(), 5000);
                    access.set(id, (answer) => {
                        clearTimeout(timer);
                        access.delete(id);
                        if (answer) resolve(answer);
                        else reject(Error("No peer access"));
                    });
                    post({ op: "access", app, account, id, live: listeners.has(app) });
                });
            },
            notice(app, account, kind) {
                post({ op: "notice", app, account, kind });
            },
        });
        running = session;
        wake();
        const previous = [...registered];
        void session.ready
            .then(async () => {
                if (!previous.length) return;
                const instance = await session.instance();
                if (session !== running || stopped) return;
                for (const app of previous) if (registered.has(app)) post({ op: "live-event", app, event: { reset: true, instance } });
            })
            .catch(lost);
        session.update(apps);
    }
    function detach(app: string) {
        registered.delete(app);
        listeners.delete(app);
        running?.detach(app);
        if (!listeners.size && !apps.length) stop();
    }
    const generations = new Map<string, number>();
    let operations = 0;
    async function front(app: string, m: Record<string, unknown>) {
        const id = m.id;
        if (!Number.isSafeInteger(id)) return;
        const reply = (value?: unknown, error?: string) => post({ op: "live-result", id, app, value, error });
        if (m.action === "absent") {
            generations.set(app, (generations.get(app) ?? 0) + 1);
            detach(app);
            wake();
            return reply(true);
        }
        const generation = generations.get(app) ?? 0;
        const active = () => !stopped && listeners.has(app) && (generations.get(app) ?? 0) === generation;
        if (operations >= 128) return reply(undefined, "Too many requests");
        operations++;
        try {
            if (m.action === "present") {
                if (!listeners.has(app) && listeners.size >= 64) throw Error();
                listeners.add(app);
                open(false);
                if (!running)
                    await new Promise<void>((resolve) => {
                        const done = () => {
                            waiting.delete(done);
                            clearTimeout(timer);
                            resolve();
                        };
                        const timer = setTimeout(done, 10000);
                        waiting.add(done);
                    });
                const started = running;
                if (!started || !active()) throw Error();
                await started.ready;
                const instance = await started.instance();
                if (!active() || running !== started) throw Error();
                registered.add(app);
                reply(instance);
                started.live.resume(app);
                return;
            }
            const session = running;
            if (!session || !active()) throw Error();
            const result = await session.live.command(app, m);
            if (!active() || session !== running) throw Error();
            reply(result);
        } catch {
            if (m.action === "present" && active()) detach(app);
            if (m.action === "status") reply("hidden");
            else if (m.action === "receipts") reply(false);
            else reply(undefined, "Peer unavailable");
        } finally {
            operations--;
        }
    }
    return {
        attached(app: string) {
            return registered.has(app);
        },
        get stats() {
            return running?.stats;
        },
        start() {
            post({ op: "chain" });
        },
        active(value: boolean) {
            if (unlocked === value) return;
            unlocked = value;
            if (!value) stop();
            else open();
        },
        command(input: unknown) {
            if (stopped || !input || typeof input !== "object") return;
            const m = input as Record<string, unknown>;
            if (m.user !== user || m.chain !== chain) return;
            if (typeof m.app === "string" && appNamePattern.test(m.app)) {
                if (m.op === "live") {
                    void front(m.app, m);
                    return;
                }
                if (m.op === "decline" && typeof m.account === "string" && typeof m.instance === "string" && typeof m.call === "string") {
                    running?.live.decline(m.app, m.account, m.instance, m.call);
                    return;
                }
            }
            if (
                m.op === "apps" &&
                Array.isArray(m.apps) &&
                m.apps.length <= 64 &&
                m.apps.every((n) => typeof n === "string" && appNamePattern.test(n))
            ) {
                apps = [...new Set<string>(m.apps)];
                if (!apps.length && !listeners.size) stop();
                else open();
            } else if (m.op === "flush" && typeof m.app === "string" && apps.includes(m.app)) {
                running?.flush(m.app);
            } else if (m.op === "answer" && typeof m.id === "number") {
                const a = m.value as PeerAccess | undefined;
                if (
                    a &&
                    typeof a.receive === "boolean" &&
                    (a.contact === undefined || typeof a.contact === "boolean") &&
                    typeof a.receipts === "boolean" &&
                    typeof a.notify === "boolean" &&
                    ["online", "away", "hidden"].includes(a.presence)
                )
                    access.get(m.id)?.(a);
                else access.get(m.id)?.();
            } else if (typeof m.app === "string" && typeof m.account === "string" && isAccountName(m.account) && apps.includes(m.app)) {
                if (m.op === "status") void running?.status(m.app, m.account).catch(() => {});
                if (m.op === "fetch" && Number.isSafeInteger(m.id) && m.cid instanceof Uint8Array && m.cid.length === 36) {
                    const session = running;
                    void (async () => {
                        const data = await session?.fetch(m.app as string, m.account as string, m.cid as Uint8Array).catch(() => undefined);
                        post({ op: "result", id: m.id, data: session === running ? data : undefined });
                    })();
                }
            }
        },
        close() {
            stopped = true;
            wake();
            stop();
            listeners.clear();
        },
    };
}
