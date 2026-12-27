import { introLink, type SocketLike } from "../../../../Home/ui/src/intro-link";
import { resolvedIntroCodec } from "../../../../Home/ui/src/intro-codec";
import { peerSession } from "./peer-session";
import { type PeerHost } from "./peer-service";
import { type PeerPort } from "./peer-transport";

type HomeHost = Pick<PeerHost, "invoke" | "user" | "unlocked"> & {
    chain: string;
    ticket(): Promise<{ ticket: string; socket: string }>;
    codec: () => ReturnType<typeof resolvedIntroCodec>;
    post(event: object): void;
};

function endpoint(opts: HomeHost, lost: () => void): PeerPort {
    let instance = "",
        accept!: (v: string) => void,
        stopped = false;
    const opened = new Promise<string>((resolve) => {
        accept = resolve;
    });
    let incoming: Parameters<PeerPort["onMessage"]>[0] | undefined;
    const link = introLink({
        as: opts.user,
        ticket: opts.ticket,
        open(url) {
            const ws = new WebSocket(url);
            ws.addEventListener("close", () => {
                if (!stopped && instance) lost();
            });
            return ws as unknown as SocketLike;
        },
        codec: async () => opts.codec(),
        opened(id) {
            if (!stopped) {
                instance = id;
                accept(id);
            }
        },
        later(run, ms) {
            const handle = setTimeout(run, ms);
            return () => clearTimeout(handle);
        },
        delivery(m) {
            if (!stopped && m.app === "supervisor" && m.kind === 0) incoming?.({ from: m.from, instance: m.instance, data: m.data });
        },
    });
    return {
        async present() {
            if (!stopped) link.labels(["supervisor"]);
        },
        instance: () => opened,
        async send(to, data, at) {
            if (stopped || (await link.send(to, "supervisor", 0, data, at)) !== "accepted") throw Error("Peer unavailable");
        },
        onMessage(f) {
            incoming = f;
            return () => {
                incoming = undefined;
            };
        },
        absent() {
            stopped = true;
            incoming = undefined;
            accept("");
            link.close();
        },
    };
}

export function homePeers(opts: HomeHost) {
    return peerSession({ ...opts, open: (lost) => endpoint(opts, lost) });
}
