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

export const startPeer = (plugin: ChatPlugin, port: PeerPort): (() => void) => {
    let over = false;
    const quiet = () => undefined;
    const heard = (message: { from: string; instance: string; data: Uint8Array }) => void plugin.call("peer_in", { from: message.from, instance: message.instance, bytes: toHex(message.data) }).catch(quiet);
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
        plugin.on("status", () => void knock()),
    ];
    void port.present().then(knock, quiet);
    return () => {
        over = true;
        stops.forEach((stop) => stop());
    };
};
