// One independent endpoint per signed-in account and device. XIntro routes only to the
// same account. Bind the two ephemeral socket ids and the SDP (including DTLS
// fingerprints) with Vault before accepting any description from the introducer.
export type Intro = { instance: string; send(bytes: Uint8Array, to?: string): Promise<void>; close(): void };
export type Seal = (direction: "seal" | "open", data: Uint8Array) => Promise<Uint8Array>;
export type Progress = "syncing" | "synced" | "error";
export type Replica = {
    connect(
        send: (bytes: Uint8Array) => Promise<void>,
        progress: (state: Progress) => void,
    ): {
        receive(bytes: Uint8Array): Promise<void>;
        close(): void;
    };
};
export type DeviceStatus = {
    phase: "connecting" | "waiting" | "offline" | "locked" | "error" | Progress;
    peers: number;
    online: boolean;
    synced: boolean;
    received: number;
    sent: number;
};
export type Discover = (
    receive: (from: string, bytes: Uint8Array) => void,
    lost: () => void,
    signal: AbortSignal,
) => Promise<Intro>;
const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true });
const LABEL = "psibase-shared-1";
const valid = (id: string) => /^[a-fA-F0-9]{16}$/.test(id);
type Peer = {
    pc: RTCPeerConnection;
    channel?: RTCDataChannel;
    session?: ReturnType<Replica["connect"]>;
    timeout: ReturnType<typeof setTimeout>;
    progress: Progress;
    nonce: string;
};

async function gather(pc: RTCPeerConnection, type: "offer" | "answer") {
    await pc.setLocalDescription(type === "offer" ? await pc.createOffer() : await pc.createAnswer());
    if (pc.iceGatheringState !== "complete")
        await new Promise<void>((resolve) => {
            const done = () => {
                clearTimeout(timer);
                pc.onicegatheringstatechange = null;
                resolve();
            };
            const timer = setTimeout(done, 2000);
            pc.onicegatheringstatechange = () => {
                if (pc.iceGatheringState === "complete") done();
            };
        });
    const sdp = pc.localDescription?.sdp;
    if (!sdp) throw Error("no local description");
    return sdp;
}

export function deviceLink(discover: Discover, seal: Seal, store: Replica, changed: (s: DeviceStatus) => void) {
    const peers = new Map<string, Peer>();
    let intro: Intro | undefined, controller: AbortController | undefined, retry: ReturnType<typeof setTimeout> | undefined;
    let wanted = false,
        closed = false,
        received = 0,
        sent = 0,
        backoff = 1000;
    let phase: DeviceStatus["phase"] = "offline";
    const status = (): DeviceStatus => {
        const active = [...peers.values()].filter((p) => p.session);
        const synced = active.length > 0 && active.every((p) => p.progress === "synced");
        const state = active.some((p) => p.progress === "error")
            ? "error"
            : synced
              ? "synced"
              : active.length
                ? "syncing"
                : phase;
        return { peers: active.length, online: !!intro, phase: state, synced, received, sent };
    };
    const report = () => changed(status());
    function drop(id: string, p: Peer) {
        if (peers.get(id) !== p) return;
        peers.delete(id);
        clearTimeout(p.timeout);
        p.session?.close();
        p.channel?.close();
        p.pc.close();
        report();
    }
    function stop(reason: DeviceStatus["phase"]) {
        clearTimeout(retry);
        controller?.abort();
        controller = undefined;
        const prev = intro;
        intro = undefined;
        phase = reason;
        prev?.close();
        for (const [id, p] of peers) drop(id, p);
        report();
    }
    function reconnect(reason: DeviceStatus["phase"]) {
        stop(reason);
        if (!wanted || closed) return;
        retry = setTimeout(() => void online(true), backoff);
        backoff = Math.min(30000, backoff * 2);
    }
    function session(id: string, p: Peer, c: RTCDataChannel) {
        if (peers.get(id) !== p || p.channel || c.label !== LABEL || !c.ordered) {
            c.close();
            return;
        }
        p.channel = c;
        c.binaryType = "arraybuffer";
        c.onclose = c.onerror = () => drop(id, p);
        c.onopen = () => {
            if (peers.get(id) !== p) return c.close();
            clearTimeout(p.timeout);
            p.session = store.connect(
                async (data) => {
                    if (data.byteLength > 49152) throw Error("oversize sync frame");
                    while (c.readyState === "open" && c.bufferedAmount > 262144) await new Promise((r) => setTimeout(r, 20));
                    if (c.readyState !== "open" || peers.get(id) !== p) throw Error("sync disconnected");
                    c.send(new Uint8Array(data));
                    sent++;
                },
                (progress) => {
                    p.progress = progress;
                    report();
                    if (progress === "error") {
                        phase = "error";
                        queueMicrotask(() => drop(id, p));
                    }
                },
            );
            phase = "waiting";
            backoff = 1000;
            report();
        };
        let input = Promise.resolve(),
            queued = 0;
        c.onmessage = ({ data }) => {
            if (!(data instanceof ArrayBuffer) || data.byteLength > 49152 || !p.session || ++queued > 256) return drop(id, p);
            received++;
            input = input
                .then(async () => {
                    if (peers.get(id) === p) await p.session!.receive(new Uint8Array(data));
                })
                .catch(() => drop(id, p))
                .finally(() => {
                    queued--;
                });
        };
    }
    function make(id: string, nonce: string) {
        const pc = new RTCPeerConnection({ iceServers: [] });
        const p: Peer = { pc, nonce, progress: "syncing", timeout: setTimeout(() => drop(id, p), 18000) };
        peers.set(id, p);
        pc.onconnectionstatechange = () => {
            if (["failed", "closed"].includes(pc.connectionState)) drop(id, p);
        };
        pc.oniceconnectionstatechange = () => {
            if (["failed", "closed"].includes(pc.iceConnectionState)) drop(id, p);
        };
        return p;
    }
    // All of the account's devices share XIntro's rate budget. Retry only
    // explicit rate refusals. Never resend a possibly delivered description.
    async function send(current: Intro, bytes: Uint8Array, to?: string) {
        for (let attempt = 0; current === intro; attempt++) {
            try {
                return await current.send(bytes, to);
            } catch (e) {
                if (!(e instanceof Error) || e.message !== "rate" || attempt >= 9) throw e;
                await new Promise<void>((done) => setTimeout(done, 500 + Math.random() * 1000));
            }
        }
    }
    async function describe(current: Intro, id: string, p: Peer, type: "offer" | "answer") {
        const sdp = await gather(p.pc, type);
        if (peers.get(id) !== p) return;
        const bytes = await seal("seal", encoder.encode(current.instance + id + p.nonce + sdp));
        if (bytes.length > 4095) throw Error("device description exceeds introducer limit");
        const packet = new Uint8Array(bytes.length + 1);
        packet[0] = type === "offer" ? 2 : 3;
        packet.set(bytes, 1);
        if (current === intro && peers.get(id) === p) await send(current, packet, id);
    }
    async function signal(current: Intro, id: string, bytes: Uint8Array) {
        const local = current.instance;
        if (!valid(id) || id === local || bytes.length > 4096 || !bytes.length) return;
        const kind = bytes[0],
            offerer = local < id;
        if ((kind === 0 || kind === 1) && bytes.length === 1) {
            if (peers.has(id) || peers.size >= 8) return;
            if (!offerer) {
                if (kind === 0) await send(current, Uint8Array.of(1), id);
                return;
            }
            const p = make(id, crypto.randomUUID());
            session(id, p, p.pc.createDataChannel(LABEL));
            await describe(current, id, p, "offer");
            return;
        }
        if (kind !== (offerer ? 3 : 2)) return;
        const answerTo = peers.get(id);
        if (offerer ? !answerTo || answerTo.pc.remoteDescription : !!answerTo || peers.size >= 8) return;
        const text = decoder.decode(await seal("open", bytes.subarray(1)));
        if (intro !== current || !text.startsWith(id + local) || peers.get(id) !== answerTo) return;
        const nonce = text.slice(32, 68),
            sdp = text.slice(68);
        if (!/^[0-9a-f-]{36}$/.test(nonce) || !sdp.startsWith("v=0")) return;
        if (answerTo) {
            if (answerTo.nonce === nonce) await answerTo.pc.setRemoteDescription({ type: "answer", sdp });
        } else {
            const p = make(id, nonce);
            p.pc.ondatachannel = (e) => session(id, p, e.channel);
            await p.pc.setRemoteDescription({ type: "offer", sdp });
            await describe(current, id, p, "answer");
        }
    }
    async function online(value: boolean) {
        if (closed) return;
        wanted = value;
        if (!value) {
            stop("offline");
            return;
        }
        if (controller) return;
        clearTimeout(retry);
        const next = (controller = new AbortController());
        phase = "connecting";
        report();
        const lost = () => {
            if (controller === next) reconnect("offline");
        };
        try {
            const current = await discover(
                (from, bytes) => {
                    const connection = intro;
                    if (controller !== next || !connection) return;
                    void signal(connection, from, bytes).catch((error) => {
                        if (intro !== connection) return;
                        const p = peers.get(from);
                        if (p && !p.session) drop(from, p);
                        phase = error?.message === "locked" ? "locked" : "error";
                        report();
                    });
                },
                lost,
                next.signal,
            );
            if (next.signal.aborted) return current.close();
            intro = current;
            if (!valid(current.instance)) throw Error("invalid socket id");
            await send(current, Uint8Array.of(0));
            if (current !== intro) return;
            phase = "waiting";
            report();
        } catch {
            lost();
        }
    }
    // A fresh greeting also recovers from missed announcements and a newly unlocked Vault.
    const tick = setInterval(() => {
        if (intro) void intro.send(Uint8Array.of(0)).catch(() => {});
    }, 30000);
    return {
        online,
        status,
        close() {
            closed = true;
            clearInterval(tick);
            stop("offline");
        },
    };
}
