import { type EventInfo, type Ticket, when } from "./plugin";

type Reply = { publicKey?: string; ready?: boolean; offline?: boolean };
export const homeOrigin = () =>
    location.protocol +
    "//home." +
    location.host.slice(location.host.indexOf(".") + 1);
export const framed = () => parent !== window;
export function home(
    op:
        | "reconcile"
        | "status"
        | "sync"
        | "show"
        | "key"
        | "remove"
        | "suspend"
        | "camera",
    fields: Record<string, unknown> = {},
): Promise<Reply> {
    return new Promise((resolve, reject) => {
        if (!framed())
            return reject(
                new Error("Open Tickets inside Psibase Home on this device."),
            );
        const id = crypto.randomUUID();
        const origin = homeOrigin();
        const done = () => {
            removeEventListener("message", receive);
            clearTimeout(timer);
        };
        const receive = (event: MessageEvent) => {
            const data = event.data;
            if (
                event.origin !== origin ||
                event.source !== parent ||
                data?.type !== "psibase-pass-result" ||
                data.id !== id
            )
                return;
            done();
            if (data.ok) resolve(data);
            else
                reject(
                    new Error(
                        data.error || "Could not save the ticket in Home.",
                    ),
                );
        };
        const timer = setTimeout(
            () => {
                done();
                reject(
                    new Error(
                        "Open the latest Psibase Home with offline ticket support.",
                    ),
                );
            },
            ["status", "remove", "suspend", "reconcile"].includes(op)
                ? 6000
                : 180000,
        );
        addEventListener("message", receive);
        parent.postMessage({ ...fields, type: "psibase-pass", op, id }, origin);
    });
}
const hex = (bytes: Uint8Array) =>
    Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
export async function commitment(key?: string) {
    if (!key || !/^0[23][a-f0-9]{64}$/.test(key))
        throw new Error("No admission key available.");
    const bytes = Uint8Array.from(key.match(/../g)!, (s) => parseInt(s, 16));
    return new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
}
export async function register(nftId: number, prepare: boolean) {
    return prepare
        ? commitment((await home("key", { nftId })).publicKey)
        : new Uint8Array();
}
export type Saved = "online" | "ready" | "locked" | "other" | "none";
export async function syncPass(
    t: Ticket,
    e: EventInfo,
    block: number,
    unlock = false,
): Promise<Saved> {
    const { publicKey } = await home("status", { nftId: t.id });
    if (!publicKey) return t.key.length ? "other" : "none";
    if (
        t.key.length !== 32 ||
        t.context.length !== 32 ||
        hex(await commitment(publicKey)) !== hex(t.key)
    ) {
        await home("suspend", { nftId: t.id, block });
        return t.key.length ? "other" : "none";
    }
    const reply = await home("sync", {
        nftId: t.id,
        block,
        revision: String(t.revision),
        publicKey,
        context: hex(t.context),
        title: e.title,
        venue: e.venue,
        when: when(e),
        unlock,
    });
    return reply.ready ? (reply.offline ? "ready" : "online") : "locked";
}
