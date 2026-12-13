// THE STORES AS THE PAGE HAS THEM, LIVE: the network (the Files plugin), each
// host (x-files, through the one seam), this device (the browser's own
// private folder). The one place that knows where the page is, how a request
// leaves it, and that the dock is asked for a host outside the network.
// What draws them (hooks, components) takes what `liveStores` returns.
import { HostRefused, dock } from "@psibase/common-lib";

import type { ChainPlugin } from "./chain-plugin";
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
    /** The network itself, where the app has the Files plugin to reach it (the Files page); else undefined. */
    chain: ChainStore | undefined;
    device: DeviceStore;
    /** The store of a host's domain: one per domain for the page's life (its session and verification are in it). */
    host(domain: string): HostStore;
    /** Asks the dock to ask the person whether Files may contact a host outside the network. Inside their press. true: it may. */
    allow(domain: string): Promise<boolean>;
    transfers: Transfers;
    stores(): Store[];
};

// TO BE REMOVED, with nothing kept beside the one path (packages/local/XFiles/XFILES.md, "Reaching a host: one
// path, enforced in one place"): WHEN the dock can write the supervisor's outside list AND the supervisor's
// /outside.html can be run on a development network. Nothing new is to be built on it.
/**
 * A HOST OUTSIDE THE NETWORK IS ASKED BY THE DOCK, for a domain the person approved for this app there
 * (`dock.hosts`). What the dock would not do is told as the seam tells it: `NotAllowed` "not-approved".
 */
export const homeTransport: Transport = async (domain, request) => {
    try {
        const got = await dock.hosts.fetch(domain, { method: request.method, path: doorPath(request.path), body: request.body, token: request.token, json: request.json, range: request.range });
        return { status: got.status, state: got.state, body: got.body, size: got.size };
    } catch (e) {
        if (e instanceof HostRefused && (e.reason === "not-approved" || e.reason === "no-dock")) throw new NotAllowed(domain, "not-approved", e.message);
        throw e;
    }
};

/**
 * `hosts`: the app's own plugin (its `<app>.hosts` interface, `xfiles-client`); `app`: that app's account.
 * `chain`: the Files app's plugin, on the Files page only.
 */
export const liveStores = async (with_: { hosts: HostsPlugin; app: string; chain?: ChainPlugin }, where: { protocol: string; host: string } = window.location): Promise<Live> => {
    const plugin = with_.hosts;
    const root = rootOf(where.host);
    const port = where.host.split(":")[1] ?? "";
    const keys = pluginKeys(plugin, with_.app);
    const seam = new Seam({
        root,
        direct: directTransport(where.protocol, port),
        viaHome: homeTransport,
        // The chain's word, through the person's own node (the plugin asks the Hosts registry).
        registered: async (domain) => (await plugin.call("host_listed", { domain })).length > 0,
    });
    const chain = with_.chain ? new ChainStore(with_.chain, root) : undefined;
    const device = new DeviceStore(await browserDir());
    const hosts = new Map<string, HostStore>();
    const host = (domain: string) => hosts.get(domain) ?? hosts.set(domain, new HostStore(domain, seam, keys)).get(domain)!;
    const stores = (): Store[] => [device, ...(chain ? [chain] : []), ...hosts.values()];
    return { root, seam, chain, device, host, allow: (domain) => dock.hosts.allow(domain, { ask: true }), transfers: new Transfers(stores, localJournal(window.localStorage)), stores };
};
