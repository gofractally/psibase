// THE STORES AS THE PAGE HAS THEM, LIVE: the network (the Files plugin), each
// host (x-files, through the one seam), this device (the browser's own
// private folder). The one place that knows where the page is, how a request
// leaves it, and that the dock is asked for a host outside the network.
// What draws them (hooks, components) takes what `liveStores` returns.
import { HostRefused, dock } from "@psibase/common-lib";

import type { FilesPlugin } from "../lib/plugin";
import { ChainStore } from "./chain-store";
import { DeviceStore, browserDir } from "./device-store";
import { HostStore } from "./host-store";
import { type HostsPlugin, pluginKeys } from "./plugin-keys";
import { NotAllowed, Seam, type Transport, directTransport, doorPath, rootOf } from "./seam";
import { Transfers, localJournal } from "./transfer";
import type { Store } from "./types";

export type Live = {
    /** The network's root, as hosts under it are reached directly. */
    root: string;
    seam: Seam;
    chain: ChainStore;
    device: DeviceStore;
    /** The store of a host's domain: one per domain for the page's life (its session and verification are in it). */
    host(domain: string): HostStore;
    /** Asks the dock to ask the person whether Files may contact a host outside the network. Inside their press. true: it may. */
    allow(domain: string): Promise<boolean>;
    transfers: Transfers;
    stores(): Store[];
};

/**
 * A HOST OUTSIDE THE NETWORK IS ASKED BY THE DOCK, for a domain the person approved for this app there
 * (`dock.hosts`). What the dock would not do is told as the seam tells it: `NotAllowed` "not-approved".
 */
export const homeTransport: Transport = async (domain, request) => {
    // (The dock's request has no `Range`: a part of another account's file is read at hosts of the network only, for now.)
    if (request.range) throw new Error(`reading part of a file at ${domain}, a host outside the network, is not built`);
    try {
        const got = await dock.hosts.fetch(domain, { method: request.method, path: doorPath(request.path), body: request.body, token: request.token, json: request.json });
        return { status: got.status, state: got.state, body: got.body };
    } catch (e) {
        if (e instanceof HostRefused && (e.reason === "not-approved" || e.reason === "no-dock")) throw new NotAllowed(domain, "not-approved", e.message);
        throw e;
    }
};

export const liveStores = async (plugin: FilesPlugin & HostsPlugin, where: { protocol: string; host: string } = window.location): Promise<Live> => {
    const root = rootOf(where.host);
    const port = where.host.split(":")[1] ?? "";
    const keys = pluginKeys(plugin);
    const seam = new Seam({
        root,
        direct: directTransport(where.protocol, port),
        viaHome: homeTransport,
        // The chain's word, through the person's own node (the plugin asks the Hosts registry).
        registered: async (domain) => (await plugin.call("host_listed", { domain })).length > 0,
    });
    const chain = new ChainStore(plugin, root);
    const device = new DeviceStore(await browserDir());
    const hosts = new Map<string, HostStore>();
    const host = (domain: string) => hosts.get(domain) ?? hosts.set(domain, new HostStore(domain, seam, keys)).get(domain)!;
    const stores = (): Store[] => [device, chain, ...hosts.values()];
    return { root, seam, chain, device, host, allow: (domain) => dock.hosts.allow(domain, { ask: true }), transfers: new Transfers(stores, localJournal(window.localStorage)), stores };
};
