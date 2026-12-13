// CHAT AND THE PEER INTRODUCER (`dock.peer` of common-lib): the page is the only one that reaches it, so the page
// carries, and reads nothing. Everything that goes either way is an envelope of Chat's published message schema
// (../../core/src/schema.rs; `/message-schema` of this site), which the plugin packs and opens: this file passes
// bytes.
//
//   - What arrives for Chat is handed to the plugin (`peer_in`) with who sent it: the account AND the instance,
//     which are the node's words (never the envelope's).
//   - The plugin's `peer_send` is sent: to the instance it names, or to every instance of the account. Where the
//     dock says the account cannot be reached (its provider is another node, or that instance is gone) the plugin
//     is told that it is not here (`presence`): what is written for it goes by the mailbox.
//   - THE KNOCKS (`knocks_out`): for an account that has published no key roots nothing can be sealed, so what was written
//     waits on this device and the account is sent one clear, signed knock with no content. A knock is the request
//     of the call `knock`: its replies (a `welcome` from each instance of the account that has a key by now) are
//     handed to the plugin like anything else. When the dock took the knock the plugin is told (`knock_sent`), and
//     it is not sent again. Outside the dock there is no introducer: nothing is sent, and the knock stays wanted.
import { type ChatPlugin, type Hex, fromHex, toHex } from "@/plugin";

/** As much of `dock.peer` as is used. */
export interface PeerPort {
    present(): Promise<void>;
    onMessage(handler: (message: { from: string; instance: string; data: Uint8Array }) => void): () => void;
    send(account: string, bytes: Uint8Array, instance?: string): Promise<void>;
    call(account: string, bytes: Uint8Array, options?: { instance?: string; onReply?(reply: { from: string; instance: string; data: Uint8Array }): void }): { replies: Promise<unknown[]>; close(): void };
}

/** How many blobs that came before Chat was open are kept for it, and for how long (a call's offer is good for two minutes). */
export const EARLY_MAX = 32;
export const EARLY_MS = 120_000;
export const EARLY_AGAIN_MS = 400;

export const startPeer = (plugin: ChatPlugin, port: PeerPort): (() => void) => {
    let over = false;
    const quiet = () => undefined;
    // WHAT ARRIVES BEFORE CHAT IS OPEN WAITS FOR IT. A page the dock loaded behind (for what it held while Chat was
    // closed) is handed those blobs the moment it says it is here, which is before the plugin has opened Chat for
    // the account (its keys): the plugin refuses them then, and a call's offer among them was lost. They are kept
    // here, a few and not for long, and handed again when the plugin says Chat is open (`status`).
    type Blob = { from: string; instance: string; data: Uint8Array };
    let early: { blob: Blob; at: number }[] = [];
    let again: ReturnType<typeof setTimeout> | undefined;
    // (The plugin speaks (`status`) more than once while Chat is being opened: a blob it still refuses as "not open"
    // is kept again, with the time it first came, until Chat is open or its time is up.)
    const hand = (blob: Blob, at: number) =>
        void plugin.call("peer_in", { from: blob.from, instance: blob.instance, bytes: toHex(blob.data) }).catch((error: unknown) => {
            const why = String((error as { message?: unknown } | null)?.message ?? error);
            console.debug(`chat: what arrived from @${blob.from} was not taken: ${why.slice(0, 200)}`);
            if (over || !/not open/i.test(why)) return;
            early = [...early.filter((kept) => Date.now() - kept.at < EARLY_MS), { blob, at }].slice(-EARLY_MAX);
            // (Tried again shortly whether or not the plugin speaks: it need not say anything when Chat was open
            // on this device before and opens again.)
            again ??= setTimeout(() => {
                again = undefined;
                opened();
            }, EARLY_AGAIN_MS);
        });
    const heard = (message: Blob) => hand(message, Date.now());
    const opened = () => {
        if (over) return;
        const kept = early.filter((one) => Date.now() - one.at < EARLY_MS);
        early = [];
        for (const one of kept) hand(one.blob, one.at);
    };
    /** The accounts a knock is on its way to. */
    const knocking = new Set<string>();
    const knock = async () => {
        let out: { to: string; instance: string; bytes: Hex }[];
        try {
            out = await plugin.call("knocks_out", {});
        } catch {
            return;
        }
        for (const one of out) {
            if (over || knocking.has(one.to)) continue;
            knocking.add(one.to);
            // (The call is over when its time is up: the dock took it then, whoever was or was not there to hear.)
            port.call(one.to, fromHex(one.bytes), { onReply: heard })
                .replies.then(() => plugin.call("knock_sent", { to: one.to }))
                .catch(quiet)
                .finally(() => knocking.delete(one.to));
        }
    };
    const stops = [
        port.onMessage(heard),
        plugin.on(
            "peer_send",
            ({ to, instance, bytes }) =>
                void port.send(to, fromHex(bytes), instance || undefined).catch((error: unknown) => {
                    const code = (error as { code?: unknown } | null)?.code;
                    if (!over && (code === "unreachable" || code === "no-instance")) void plugin.call("presence", { accounts: [{ account: to, online: false }] }).catch(quiet);
                }),
        ),
        plugin.on("knock_wanted", () => void knock()),
        // (Chat was opened: what is held is known now.)
        plugin.on("status", () => (opened(), void knock())),
    ];
    void port.present().then(knock, quiet);
    return () => {
        over = true;
        if (again !== undefined) clearTimeout(again);
        stops.forEach((stop) => stop());
    };
};
