// Start-up prefetch of the plugins an app used last time.
//
// The loader finds an app's plugins by walking: fetch a plugin, parse it,
// read what it imports, fetch those, and so on. Every level waits for the one
// before, so over a real network a page waits a round trip per level (and one
// more per service for its dependency map) before its first call can run.
//
// The walk is left exactly as it is. This only remembers, per app, which
// plugins and services the walk ended up needing, and at the next start asks
// for all of them at once. When the walk then reaches a plugin its bytes are
// already here. A remembered list that is out of date costs a wasted request
// or misses a new plugin, which the walk then fetches as before; it cannot
// make the supervisor load anything the walk would not.
import { QualifiedPluginId, siblingUrl } from "@psibase/common-lib";

import { guestBearerFor } from "../guest-session";
import { currentVersions, fileKey, keepFile, keepsAny, keptFile } from "./file-cache";
import { isPluginId } from "./plugin-name";

const KEY = "psibase.plugin-graph.v1";
const LIMIT = 120;

type Stored = Record<string, string[]>;

// The record has NO PROTOTYPE: it is read by an app's name, a word from
// outside, and so its only entries are those of the storage's text, copied
// one by one (a key `__proto__` in that text is an entry like any other).
const read = (): Stored => {
    const stored: Stored = Object.create(null);
    try {
        Object.assign(stored, JSON.parse(window.localStorage.getItem(KEY) ?? "{}"));
    } catch {
        // Nothing readable is kept: an empty record.
    }
    return stored;
};

/** Where a plugin's file is served. */
export const pluginUrl = ({ service, plugin }: QualifiedPluginId): string => {
    return siblingUrl(null, service, `/${plugin}.wasm`);
};

const isHost = (service: string) => service === "wasi" || service === "supervisor";

let app: string | undefined;
const seen = new Set<string>();
const failed = new Set<string>();
const bytes = new Map<string, Promise<Uint8Array | undefined>>();
const maps = new Map<string, Promise<unknown | undefined>>();
let timer: number | undefined;

const persist = () => {
    if (!app) return;
    const all = read();
    const merged = new Set([...(all[app] ?? []), ...seen]);
    for (const id of failed) merged.delete(id);
    all[app] = [...merged].slice(-LIMIT);
    try {
        window.localStorage.setItem(KEY, JSON.stringify(all));
    } catch {
        // Only an optimisation.
    }
};

// A page that is left while the list is still growing keeps what it has.
window.addEventListener("pagehide", persist);

/** Notes a plugin the loader has asked for. */
export const notePlugin = (id: QualifiedPluginId) => {
    if (isHost(id.service)) return;
    const key = `${id.service}:${id.plugin}`;
    if (seen.has(key)) return;
    seen.add(key);
    window.clearTimeout(timer);
    timer = window.setTimeout(persist, 200);
};

/**
 * Notes plugins as ones `forApp` needs, for an app that is not this page's:
 * when that app is opened, they are asked for at once like any it used
 * before (warm.ts prepares an app's plugins ahead).
 */
export const noteFor = (forApp: string, ids: QualifiedPluginId[]) => {
    const all = read();
    const merged = new Set(all[forApp] ?? []);
    for (const id of ids) if (!isHost(id.service)) merged.add(`${id.service}:${id.plugin}`);
    all[forApp] = [...merged].slice(-LIMIT);
    try {
        window.localStorage.setItem(KEY, JSON.stringify(all));
    } catch {
        // Only an optimisation.
    }
};

const quietBytes = async (url: string): Promise<Uint8Array | undefined> => {
    try {
        const token = guestBearerFor(url);
        const res = await fetch(url, {
            headers: token ? [["Authorization", `Bearer ${token}`]] : [],
        });
        if (!res.ok) return undefined;
        const got = new Uint8Array(await res.arrayBuffer());
        void keepFile(url, res.headers.get("ETag"), got);
        return got;
    } catch {
        return undefined;
    }
};

// The file from the device when `sites` says it is still the current one,
// otherwise from the node. A file never kept is asked for at once, without
// waiting to hear its version.
const keptOrFetched = async (
    url: string,
    key: string,
    versions: Promise<Map<string, string> | undefined>,
): Promise<Uint8Array | undefined> => {
    if (await keepsAny(url)) {
        const version = (await versions)?.get(key);
        const kept = version ? await keptFile(url, version) : undefined;
        if (kept) return kept;
    }
    return quietBytes(url);
};

/**
 * Asks at once for everything `forApp` needed last time. `serviceMap` is the
 * loader's own look-up of a service's dependency map.
 */
export const warm = (
    forApp: string,
    serviceMap: (service: string) => Promise<unknown>,
) => {
    if (app !== undefined) return;
    app = forApp;
    const services = new Set<string>();
    const wanted: { service: string; plugin: string; key: string }[] = [];
    for (const key of read()[forApp] ?? []) {
        const [service, plugin] = key.split(":");
        // A KEPT NAME IS HELD TO THE RULE THE SET'S DOORS HOLD A PLUGIN'S ID TO (plugin-name.ts): what is asked for
        // here is asked WITHOUT passing them, by a name the device kept. One that is refused is passed over:
        // no version, no file and no dependency map is asked for it.
        if (!isPluginId({ service, plugin }) || isHost(service)) continue;
        wanted.push({ service, plugin, key });
    }
    // One question for all of them.
    const versions = currentVersions(
        wanted.map((w) => ({ service: w.service, path: `/${w.plugin}.wasm` })),
    );
    for (const { service, plugin, key } of wanted) {
        const url = pluginUrl({ service, plugin });
        if (!bytes.has(url)) {
            bytes.set(
                url,
                keptOrFetched(
                    url,
                    fileKey({ service, path: `/${plugin}.wasm` }),
                    versions,
                ).then((b) => {
                    if (!b) failed.add(key);
                    return b;
                }),
            );
        }
        services.add(service);
    }
    for (const service of services) {
        if (!maps.has(service)) {
            maps.set(
                service,
                serviceMap(service).catch(() => undefined),
            );
        }
    }
};

/** The prefetched file for `url`, once; nothing if it was not asked for or failed. */
export const takeBytes = async (url: string): Promise<Uint8Array | undefined> => {
    const pending = bytes.get(url);
    if (!pending) return undefined;
    bytes.delete(url);
    return pending;
};

/** The prefetched dependency map of `service`, once. */
export const takeMap = (service: string): Promise<unknown | undefined> | undefined => {
    const pending = maps.get(service);
    if (pending) maps.delete(service);
    return pending;
};
