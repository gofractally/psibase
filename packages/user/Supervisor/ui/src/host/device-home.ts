// This lives only in Supervisor. Home is given an account and a progress
// report, never an address book, a ticket, a connection, or a key.
import { fromHex, toHex } from "../../../../../../external/psio/js/src/hex";
import { accountNumber } from "../../../../../shared-ui/lib/account-codec";
import { introCodec } from "../../../../Home/ui/src/intro-codec";
import { introLink, type SocketLike } from "../../../../Home/ui/src/intro-link";
import { deviceLink, type Discover, type DeviceStatus, type Seal } from "./device-link";
import { sharedTables, validateSharedRow } from "./device-policy";
import { sealAnswer, type VaultSaid } from "./seal";
import { createSharedTables } from "./shared-sync";
import { deviceProjections } from "./device-projection";
import { indexedDbBackend } from "./tables";

// XIntro label only. Vault reserves "supervisor" and therefore uses a
// host-reserved purpose under the signed-in Home grant (see sealWhose).
const app = "supervisor";
type Door = (op: "ks/seal" | "ks/open", user: string, app: string, name: string, data: string) => Promise<VaultSaid>;
type Home = {
    chain: string;
    user: string;
    ticket: () => Promise<{ ticket: string; socket: string }>;
    seal: Door;
    report: (status: DeviceStatus) => void;
    active?(value: boolean): void;
};
export function deviceIntro({ user, ticket }: Pick<Home, "user" | "ticket">): Discover {
    // Decode only the two already known account numbers, including tagged
    // account names. Never take a delivery from a different sender.
    const name = (id: bigint) => (id === accountNumber(user) ? user : id === accountNumber(app) ? app : "");
    return (receive, lost, signal) =>
        new Promise((resolve, reject) => {
            const timer = setTimeout(() => end(), 12000);
            let stopped = false;
            function end() {
                if (stopped) return;
                stopped = true;
                clearTimeout(timer);
                link.close();
                reject(Error("introduction closed"));
            }
            const link = introLink({
                as: user,
                ticket,
                open(url) {
                    const socket = new WebSocket(url);
                    socket.addEventListener("close", () => {
                        if (!stopped) lost();
                    });
                    return socket as unknown as SocketLike;
                },
                codec: async () => ({ pack: introCodec.pack, unpack: (data) => introCodec.unpack(data, name) }),
                delivery(message) {
                    if (message.from === user && message.app === app && message.kind === 0)
                        receive(message.instance, message.data);
                },
                opened(instance) {
                    clearTimeout(timer);
                    resolve({
                        instance,
                        close: end,
                        async send(data, to) {
                            if (stopped) throw Error("disconnected");
                            const status = await link.send(user, app, 0, data, to);
                            if (status !== "accepted") throw Error(status);
                        },
                    });
                },
                later(run, delay) {
                    const timer = setTimeout(run, delay);
                    return () => clearTimeout(timer);
                },
            });
            signal.addEventListener("abort", end, { once: true });
            link.labels([app]);
        });
}

export function deviceSeal(user: string, door: Door): Seal {
    return async (direction, data) => {
        const op = direction === "open" ? "ks/open" : "ks/seal";
        const result = sealAnswer(op, await door(op, user, "home", "device-sync-v1", toHex(data)));
        if (!result.ok) throw Error(result.code);
        return result.data instanceof Uint8Array ? result.data : fromHex(result.data);
    };
}
const idle = (phase: DeviceStatus["phase"]): DeviceStatus => ({
    phase,
    online: false,
    peers: 0,
    synced: false,
    sent: 0,
    received: 0,
});

// All Home tabs in one browser profile are a single replica. Elect one
// transport, and report its progress to the other tabs. BroadcastChannel is
// scoped to Supervisor's origin; no keys, SDP or table contents on this bus.
export function homeDevices(opts: Home) {
    const { chain, user, report } = opts;
    const key = "psibase:devices:v1:" + encodeURIComponent(chain) + ":" + encodeURIComponent(user);
    const stop = new AbortController();
    let release: () => void = () => {};
    let current: DeviceStatus | undefined;
    const bus = typeof BroadcastChannel !== "undefined" && navigator.locks ? new BroadcastChannel(key) : undefined;
    const show = (s: DeviceStatus) => {
        if (stop.signal.aborted) return;
        current = s;
        report(s);
        bus?.postMessage(s);
    };
    if (bus) {
        bus.onmessage = ({ data }) => {
            if (data === "status") {
                if (current) bus.postMessage(current);
            } else if (!current && typeof data?.phase === "string") report(data);
        };
        bus.postMessage("status");
    }
    async function run() {
        if (stop.signal.aborted) return;
        const backend = indexedDbBackend(chain, user);
        const projections = deviceProjections(user, backend);
        stop.signal.addEventListener("abort", projections.stop, { once: true });
        const store = createSharedTables({
            chain,
            user,
            backend,
            changed: projections.changed,
            shared: sharedTables,
            validate: validateSharedRow,
        });
        const seal = deviceSeal(user, opts.seal);
        const link = deviceLink(deviceIntro(opts), seal, store, show);
        let checking = false;
        async function refresh() {
            if (checking || stop.signal.aborted) return;
            checking = true;
            try {
                if (!navigator.onLine) {
                    opts.active?.(false);
                    projections.stop();
                    return await link.online(false);
                }
                // A locked device must stop sharing even when a WebRTC channel
                // survives a Vault lock. Probe with no user data or prompts.
                await seal("seal", new Uint8Array());
                if (!stop.signal.aborted && navigator.onLine) {
                    opts.active?.(true);
                    void projections.start();
                    await link.online(true);
                }
            } catch (e) {
                opts.active?.(false);
                projections.stop();
                await link.online(false);
                show(idle(e instanceof Error && e.message === "locked" ? "locked" : "error"));
            } finally {
                checking = false;
            }
        }
        show(idle("connecting"));
        const timer = setInterval(() => void refresh(), 30000);
        const offline = () => {
            opts.active?.(false);
            projections.stop();
            void link.online(false);
        };
        window.addEventListener("online", refresh);
        window.addEventListener("offline", offline);
        window.addEventListener("focus", refresh);
        void refresh();
        await new Promise<void>((done) => {
            release = done;
        });
        clearInterval(timer);
        window.removeEventListener("online", refresh);
        window.removeEventListener("offline", offline);
        window.removeEventListener("focus", refresh);
        link.close();
        store.close();
    }
    void (bus ? navigator.locks.request(key, { signal: stop.signal }, run) : run()).catch(() => show(idle("error")));
    return {
        close() {
            if (stop.signal.aborted) return;
            stop.abort();
            bus?.close();
            release();
        },
    };
}
