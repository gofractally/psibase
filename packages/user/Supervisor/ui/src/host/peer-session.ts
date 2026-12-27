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
    function open() {
        if (stopped || !unlocked || !apps.length || typeof RTCPeerConnection !== "function") return;
        if (running) {
            running.update(apps);
            return;
        }
        clearTimeout(retry);
        const lost = () => {
            if (running !== session) return;
            stop();
            if (!stopped && unlocked && apps.length) retry = setTimeout(open, 2000);
        };
        const session = backgroundPeers({
            user,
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
                    if (access.size >= 64 || !apps.includes(app)) return reject(Error("No background access"));
                    const id = ++last;
                    const timer = setTimeout(() => access.get(id)?.(), 5000);
                    access.set(id, (answer) => {
                        clearTimeout(timer);
                        access.delete(id);
                        if (answer) resolve(answer);
                        else reject(Error("No peer access"));
                    });
                    post({ op: "access", app, account, id });
                });
            },
            notice(app, account, kind) {
                post({ op: "notice", app, account, kind });
            },
        });
        running = session;
        void session.ready.catch(lost);
        session.update(apps);
    }
    return {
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
            if (
                m.op === "apps" &&
                Array.isArray(m.apps) &&
                m.apps.length <= 64 &&
                m.apps.every((n) => typeof n === "string" && appNamePattern.test(n))
            ) {
                apps = [...new Set<string>(m.apps)];
                if (!apps.length) stop();
                else open();
            } else if (m.op === "flush" && typeof m.app === "string" && apps.includes(m.app)) {
                running?.flush(m.app);
            } else if (m.op === "answer" && typeof m.id === "number") {
                const a = m.value as PeerAccess | undefined;
                if (
                    a &&
                    typeof a.receive === "boolean" &&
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
            stop();
        },
    };
}
