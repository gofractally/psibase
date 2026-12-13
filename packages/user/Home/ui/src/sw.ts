// THE DOCK'S SERVICE WORKER, at `home.<network>/sw.js`, for the dock's own
// origin and no other (a worker controls only its own origin: an app's
// frame, the supervisor's and the vault's are theirs, and none of their
// requests comes here). README, "Installed as an app".
//
// WHAT IT KEEPS: the dock's own shell, as built (the page, its script and
// style, the small opener frame, the icons, the manifest), each by the hash
// of its content; the network's name and the scheme, for the manifest; and
// the last answer of the network's shared scripts, used only with no
// network. WHAT IT NEVER KEEPS OR ANSWERS: who is signed in, a query, a
// transaction, anything under `/proxy/`, anything that is not a GET
// (sw-core.ts `routeOf`). So nothing here belongs to an account, and
// signing out has nothing to clear in it.
//
// A NEW BUILD is a new worker (this file's bytes carry the list of the
// shell's files). It is fetched whole into a cache of its own and WAITS:
// the page that is open keeps the build it started with. The page decides
// when it takes over (pwa.ts: at once while nobody has touched anything, at
// the next launch otherwise, or on "Update").
import { type Entry, type Meta, LATEST_KEY, LIBRARY_CACHE, MANIFEST, META_CACHE, META_KEY, SHELL, cleanMeta, ofABuild, personalise, routeOf, shellCache, stale } from "./sw-core";

// (The page's TypeScript knows no worker: what is used of one, said here.)
type Waits = { waitUntil(work: Promise<unknown>): void };
type Fetched = Waits & { request: Request; resultingClientId?: string; respondWith(answer: Promise<Response> | Response): void };
type Told = Waits & { data: unknown; source: { id?: string; postMessage(message: unknown): void } | null };
type Worker = {
    location: Location;
    registration: { waiting: unknown };
    skipWaiting(): Promise<void>;
    clients: { claim(): Promise<void> };
    addEventListener(type: "install" | "activate", listener: (event: Waits) => void): void;
    addEventListener(type: "fetch", listener: (event: Fetched) => void): void;
    addEventListener(type: "message", listener: (event: Told) => void): void;
};
const worker = self as unknown as Worker;

/** The shell's files and the build's name: written here when the dock is built (vite.config.mts `homeWorker`). */
const BUILD = JSON.parse("__HOME_PRECACHE__") as { version: string; files: Entry[] };
const SHELL_CACHE = shellCache(BUILD.version);
const KEPT = new Set(BUILD.files.map((file) => file.url));

worker.addEventListener("install", (event) => {
    event.waitUntil(
        (async () => {
            const cache = await caches.open(SHELL_CACHE);
            // FROM THE NETWORK, never from the browser's own cache: the list names this build's files.
            await Promise.all(
                BUILD.files.map(async (file) => {
                    const reply = await fetch(new Request(file.url, { cache: "reload" }));
                    if (!reply.ok) throw new Error(`${file.url}: ${reply.status}`);
                    await cache.put(file.url, reply);
                }),
            );
            // (All of it is here: this is the build a new load gets, `newer` below.)
            await (await caches.open(META_CACHE)).put(LATEST_KEY, new Response(BUILD.version));
        })(),
    );
});

worker.addEventListener("activate", (event) => {
    event.waitUntil(
        (async () => {
            for (const name of stale(await caches.keys(), BUILD.version)) await caches.delete(name);
            // (What an earlier build may have kept of the shared scripts and no build keeps now: sw-core.ts `routeOf`.)
            if (await caches.has(LIBRARY_CACHE)) {
                const library = await caches.open(LIBRARY_CACHE);
                for (const request of await library.keys()) if (routeOf({ method: "GET", url: request.url }, worker.location.origin, KEPT) !== "library") await library.delete(request);
            }
            // (The page that registered the first worker is served by it from now on, with no reload.)
            await worker.clients.claim();
        })(),
    );
});

const readMeta = async (): Promise<Meta> => {
    try {
        const told = (await caches.has(META_CACHE)) ? await (await caches.open(META_CACHE)).match(META_KEY) : undefined;
        return told ? cleanMeta(await told.json()) : {};
    } catch {
        return {};
    }
};

worker.addEventListener("message", (event) => {
    const said = event.data as { type?: unknown; meta?: unknown } | null;
    // THE PAGE'S WORD that this build may take over now.
    // (Asked plainly, not held open with the message: the browser lets it take over when the worker in place has nothing in hand.)
    if (said?.type === "skip-waiting") return void worker.skipWaiting().catch(() => undefined);
    if (said?.type === "version") return void event.source?.postMessage({ type: "version", version: BUILD.version });
    // (A page asks whether it was handed the page of a newer build than this worker's: `newer` below.)
    if (said?.type === "ahead") return void event.source?.postMessage({ type: "ahead", yes: handedNewer.has(event.source.id ?? "") });
    if (said?.type === "meta")
        event.waitUntil(
            (async () => {
                if (!(await caches.has(SHELL_CACHE))) return;
                const meta = { ...(await readMeta()), ...cleanMeta(said.meta) };
                await (await caches.open(META_CACHE)).put(META_KEY, new Response(JSON.stringify(meta), { headers: { "Content-Type": "application/json" } }));
                // (The page then has the browser read the manifest again.)
                event.source?.postMessage({ type: "meta-kept" });
            })(),
        );
});

/**
 * A file of this build's shell. NOTHING IS MADE HERE: if this build's cache is gone (sw-kill.js removed it, or the
 * browser did), nothing is kept any more and nothing is kept again; everything is then asked of the network.
 */
const kept = async (path: string) => ((await caches.has(SHELL_CACHE)) ? (await caches.open(SHELL_CACHE)).match(path) : undefined);

/** With no shell kept and no network (it should not happen: a worker is installed with its shell): said plainly. */
const nothing = () => new Response("<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>Offline</title><p style='font:17px system-ui;padding:24px'>You are offline, and this app could not be opened. Try again when you are connected.</p>", { status: 503, headers: { "Content-Type": "text/html; charset=utf-8" } });

/**
 * A NEWER BUILD WAITS behind this one (it is fetched whole; this worker goes on for the pages that are open): A NEW
 * LOAD OF THE DOCK GETS THE NEWER BUILD'S PAGE, with its script and style, from that build's cache. The browser lets
 * a waiting worker take over only when this one has nothing in hand, which can be a while (measured: a load that
 * follows a page with an app open sometimes leaves it waiting, whatever the page says); the page a person loads must
 * not wait for that. Which build: the one fetched last (`LATEST_KEY`), never a guess among the caches.
 */
/** The pages that were handed the newer build's page (while this worker lives; a page it has forgotten is told "no", and then offers the update, which is harmless). */
const handedNewer = new Set<string>();

const newer = async (path: string) => {
    if (!worker.registration.waiting) return undefined;
    if (!(await caches.has(META_CACHE))) return undefined;
    const latest = await (await (await caches.open(META_CACHE)).match(LATEST_KEY))?.text();
    if (!latest || latest === BUILD.version || !(await caches.has(shellCache(latest)))) return undefined;
    return (await caches.open(shellCache(latest))).match(path);
};

// (A cache that cannot be read is no reason to fail: the network is asked, as if there were no worker.)
const shell = async (request: Request, client?: string) => {
    const ahead = await newer(SHELL).catch(() => undefined);
    if (ahead && client) handedNewer.add(client);
    return ahead ?? (await kept(SHELL).catch(() => undefined)) ?? fetch(request).catch(nothing);
};
const file = async (request: Request, path: string) => (await kept(path).catch(() => undefined)) ?? fetch(request);

const manifest = async (request: Request) => {
    const base = (await kept(MANIFEST)) ?? (await fetch(request));
    try {
        const made = personalise((await base.clone().json()) as Record<string, unknown>, await readMeta(), self.location.origin);
        return new Response(JSON.stringify(made), { headers: { "Content-Type": "application/manifest+json", "Cache-Control": "no-cache" } });
    } catch {
        return base;
    }
};

const library = async (request: Request, path: string) => {
    if (!(await caches.has(SHELL_CACHE))) return fetch(request);
    const cache = await caches.open(LIBRARY_CACHE);
    try {
        // (Through the browser's own cache, as the page would ask: the node says `no-cache`, so it is asked each time.)
        const reply = await fetch(request);
        if (reply.ok) void cache.put(path, reply.clone());
        return reply;
    } catch (failed) {
        const last = await cache.match(path);
        if (last) return last;
        throw failed;
    }
};

worker.addEventListener("fetch", (event) => {
    const request = event.request;
    const route = routeOf({ method: request.method, url: request.url, mode: request.mode }, worker.location.origin, KEPT);
    // (Not answered here: the browser asks the network itself, as if there were no worker.)
    if (route === "pass") {
        // (A page of the build that waits asks for that build's script and style: `newer`.)
        if (worker.registration.waiting && ofABuild(request, worker.location.origin)) event.respondWith(newer(new URL(request.url).pathname).then((found) => found ?? fetch(request), () => fetch(request)));
        return;
    }
    const path = new URL(request.url).pathname;
    event.respondWith(route === "shell" ? shell(request, event.resultingClientId) : route === "file" ? file(request, path) : route === "manifest" ? manifest(request) : library(request, path));
});
