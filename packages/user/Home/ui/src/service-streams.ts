// Multiplex page subscriptions on the dock's authenticated local connection.
// A page chooses only a page-local id. The dock owns the wire channel number,
// app name and connection. No contact or private peer presence is implied.
import type { PageId } from "./carry";
import type { Delivery, Link } from "./intro-link";
import { MAX_BLOB, MAX_LABELS } from "./intro-wire";
import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";

interface Stream {
    page: PageId;
    app: string;
    service: string;
    id: string;
    channel: string;
    link: Link;
    release(): void;
}

export function serviceStreams(tell: (page: PageId, message: object) => void, local: () => Link) {
    const active = new Map<string, Stream>();
    let next = 0;
    const end = (s: Stream, reason?: string) => {
        if (!active.delete(s.channel)) return;
        s.release();
        if (reason) tell(s.page, { dock: 1, type: "service-end", id: s.id, reason });
    };
    const send = (s: Stream, kind: number, data: Uint8Array = new Uint8Array()) => {
        void s.link.send(s.service, s.app, kind, data, s.channel).then(
            status => {
                if (status !== "accepted" && active.has(s.channel)) {
                    if (kind === 241) send(s, 242);
                    end(s, status);
                }
            },
            () => end(s, "disconnected")
        );
    };
    const close = (s: Stream) => {
        end(s);
        send(s, 242);
    };
    return {
        from(page: PageId, app: string, raw: object, signedIn: boolean) {
            const { id, service, op, data } = raw as Record<string, unknown>;
            if (typeof id !== "string" || !/^[a-f0-9]{16,64}$/.test(id)) return;
            const refuse = (reason: string) => tell(page, { dock: 1, type: "service-end", id, reason });
            const old = [...active.values()].find(s => s.page === page && s.id === id && s.app === app);
            if (op === "close") { if (old) close(old); return; }
            if (!signedIn) return refuse("signed-out");
            if (!(data instanceof Uint8Array) || data.length > MAX_BLOB) return refuse("invalid");
            if (op === "write") {
                if (old) send(old, 241, data);
                else refuse("disconnected");
                return;
            }
            if (op !== "open" || old || active.size >= MAX_LABELS || typeof service !== "string" || !appNamePattern.test(service)) return refuse("invalid");
            const channel = (++next).toString(16).padStart(16, "0");
            const link = local();
            if (!link.hold) return refuse("unavailable");
            const stream: Stream = { page, app, service, id, channel, link, release: () => undefined };
            active.set(channel, stream);
            stream.release = link.hold(() => end(stream, "disconnected"));
            send(stream, 240, data);
        },
        arrive({ instance, from, app, kind, data }: Delivery) {
            const s = active.get(instance);
            if (!s || s.service !== from || s.app !== app) return;
            if (kind === 244) return end(s, "disabled");
            if (kind === 243 && data.length <= 65536)
                tell(s.page, { dock: 1, type: "service-data", id: s.id, data });
        },
        gone(page: PageId) {
            for (const s of active.values()) if (s.page === page) close(s);
        },
        reset() {
            for (const s of active.values()) end(s, "account changed");
        },
    };
}
