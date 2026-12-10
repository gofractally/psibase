// THE RELAY APP'S CLIENT PLUGIN, AS THIS PAGE USES IT: this one module.
// The pages know networks, an address looked up, and a connection made;
// which calls of the plugin give those is said here and nowhere else.
//
// The plugin's ids are bytes. A page's call is carried to its plugin as
// JSON text today (common-lib `client-plugin.ts`), where a byte sequence
// is one hex string: so an id is hex here, used as a key and never shown
// as a label.
import type { ClientPluginState } from "@psibase/common-lib";

import { keptPicture, provenPicture } from "./picture";
import { fromPlugin, toPlugin } from "./talk";
import type { Exchange } from "./windows";

/** What the pages have of the plugin: `clientPlugin()` of common-lib is one; the tests give another. */
export interface Plugin {
    call(method: string, args: Record<string, unknown>): Promise<unknown>;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
}

/** Another network, as this one holds it. */
export type Network = {
    /** The connection's id and the network's id (hex): keys, not labels. */
    channel: string;
    chain: string;
    /** What it calls itself and says of itself, as it proved here; empty: nothing yet. */
    name: string;
    description: string;
    /** Another network here calls itself the same. */
    sameName: boolean;
    /** Tokens and messages can move now. False: relay says the connection is not usable yet. */
    usable: boolean;
    /** What it sends rests on any one of its block producers. */
    anyOneProducer: boolean;
    /** When this network last took in something from it (seconds since 1970); 0: nothing held. */
    lastHeard: number;
    /** The address this device has for it; empty: none. */
    address: string;
    /** Its picture, where this device holds the one its name's proof names (a `data:` address); empty: the neutral mark. */
    picture: string;
    /** The hash its name's proof gives for its picture (hex); empty: it shows none. */
    logo: string;
};

/** When a network was connected here, and by whom; what the node no longer has is empty. */
export type Since = { by: string; time: number };

/** A network found at an address, before anything is signed. */
export type Found = {
    address: string;
    chain: string;
    name: string;
    description: string;
    anyOneProducer: boolean;
    /** This network is connected to it already. */
    connected: boolean;
    /** It is this network itself. */
    thisNetwork: boolean;
    /** Its picture, if what its window handed over hashes to what its name's proof says; empty: the neutral mark. */
    picture: string;
    /** What its own window handed over, as bytes: who its block producers are, and its name (none: it can prove none yet). */
    claim: Uint8Array;
    proof: Uint8Array;
};

/** What a network says of itself, as bytes. */
export type Own = { claim: Uint8Array; name: Uint8Array };

/** What Connect did. */
export type Made = { name: string; usable: boolean };

/** Another app's request that brought the person here: the address it asked for, and the app. */
export type Wanted = { address: string; app: string };

type Row = {
    channel: string;
    chain: string;
    name: string;
    description: string;
    same_name: string[];
    endorsed: boolean;
    any_one_producer: boolean;
    checkpoint_time: number;
    logo?: string;
};

const id = (hex: string) => hex.toLowerCase();

const networkOf = (row: Row, address: string): Network => ({
    channel: id(row.channel),
    chain: id(row.chain),
    name: row.name,
    description: row.description ?? "",
    sameName: (row.same_name ?? []).length > 0,
    usable: row.endorsed,
    anyOneProducer: row.any_one_producer,
    lastHeard: Number(row.checkpoint_time) || 0,
    address,
    picture: keptPicture(row.logo ?? ""),
    logo: (row.logo ?? "").toLowerCase(),
});

export type Relay = ReturnType<typeof relayOf>;

export const relayOf = (plugin: Plugin, exchange: Exchange) => ({
    plugin,
    /** Every network this one knows: one row a network (the usable connection where there are several). */
    async networks(): Promise<Network[]> {
        const rows: Row[] = [];
        let after: string | null = null;
        // (At most three hundred connections are read for a page of cards.)
        for (let page = 0; page < 3; page++) {
            const got = (await plugin.call("networks", { first: 100, after })) as { rows: Row[]; more: boolean };
            for (const row of got.rows) {
                const at = rows.findIndex((other) => other.chain === row.chain);
                if (at < 0) rows.push(row);
                else if (row.endorsed && !rows[at].endorsed) rows[at] = row;
            }
            after = got.rows.at(-1)?.channel ?? null;
            if (!got.more || after === null) break;
        }
        return Promise.all(
            rows.map(async (row) =>
                networkOf(
                    row,
                    await plugin
                        .call("provider", { chain: row.chain })
                        .then((address) => String(address ?? ""))
                        .catch(() => ""),
                ),
            ),
        );
    },
    /**
     * A NETWORK'S PICTURE ON A DEVICE THAT DID NOT LOOK IT UP: asked of the relay app's plugin (`logo`), which
     * fetches `branding.<its address>/network_logo` through the host's `outside` call, so ONLY WHERE THE PERSON HAS
     * PUT THAT HOST ON THEIR LIST OF OUTSIDE HOSTS for the relay app (a browser never asks: the list is the
     * supervisor's own screen). Shown only if the bytes hash to what the name's proof says, and kept then. Any
     * refusal, or a plugin without the call: "" (the neutral mark), without a word.
     */
    async fetchPicture(network: Pick<Network, "channel" | "logo">): Promise<string> {
        if (!network.logo) return "";
        try {
            const bytes = fromPlugin((await plugin.call("logo", { channel: network.channel })) as string);
            return await provenPicture(bytes, network.logo);
        } catch {
            return "";
        }
    },
    /** When it was connected and by whom: one read of this network's history. */
    async since(channel: string): Promise<Since> {
        const got = (await plugin.call("connected", { channel })) as { registered_by: string; registered_time: number };
        return { by: got.registered_by ?? "", time: Number(got.registered_time) || 0 };
    },

    /**
     * THE NETWORK AT AN ADDRESS, before anything is signed: its own
     * window is asked for what it says of itself (bytes), and the plugin
     * says what those bytes say and what this network holds of it.
     */
    async lookUp(address: string): Promise<Found> {
        const got = await exchange(address, { type: "which" });
        if (got.type !== "offered") throw new Error("no answer");
        const said = (await plugin.call("offered", { claim: toPlugin(got.claim), name: got.name.length ? toPlugin(got.name) : null })) as {
            chain: string;
            this_network: boolean;
            channel: string | null;
            name: string;
            description: string;
            any_one_producer: boolean;
            logo?: string;
        };
        return {
            address,
            chain: id(said.chain),
            name: said.name,
            description: said.description ?? "",
            anyOneProducer: said.any_one_producer,
            connected: !!said.channel,
            thisNetwork: said.this_network,
            picture: await provenPicture(got.logo, said.logo ?? ""),
            claim: got.claim,
            proof: got.name,
        };
    },
    /** CONNECT: the relay app's own transaction, with its own actions. The person signs once. */
    async connect(found: Found): Promise<Made> {
        const linked = (await plugin.call("connect", { claim: toPlugin(found.claim), name: found.proof.length ? toPlugin(found.proof) : null, provider: found.address })) as { channel: string; name: string };
        // (Whether it can be used is relay's row's to say; a row not readable yet is not called unusable.)
        const row = (await plugin.call("network", { channel: linked.channel }).catch(() => null)) as Row | null;
        return { name: linked.name || found.name, usable: row ? row.endorsed : true };
    },
    /** This network's own word of itself, as its relay app's plugin exports it (bytes): who its block producers are, and its name (none: it can prove none yet). */
    async own(): Promise<Own> {
        const claim = fromPlugin((await plugin.call("own_claim", {})) as string);
        const name = await plugin.call("export_name", { changes_known: null }).then(
            (got) => fromPlugin(got as string),
            () => new Uint8Array(),
        );
        return { claim, name };
    },
    /**
     * THE OTHER DIRECTION, in the same visit, for a person who has an account there too: this network's own word
     * (`own`, read beforehand: the window opens on the press itself) is handed to that network's window, where the
     * person presses Connect: that network's relay app's own transaction.
     */
    async connectThere(found: Found, own: Own): Promise<void> {
        const got = await exchange(found.address, { type: "connect", ...own });
        if (got.type !== "connected") throw new Error("no answer");
    },
    /** Another app's request, by the id in this page's address; null: none such (or not this person's, or closed). */
    async wanted(request: string): Promise<Wanted | null> {
        const got = (await plugin.call("wanted", { request }).catch(() => null)) as { address: string; asker: string } | null;
        return got?.address ? { address: got.address, app: got.asker ?? "" } : null;
    },
    /** Done: the request is closed and the person returns to the app that asked. The path there, where the host did not go by itself. */
    async finish(request: string): Promise<string> {
        const got = (await plugin.call("finish", { request })) as { back: string } | null;
        return got?.back ?? "";
    },
});
