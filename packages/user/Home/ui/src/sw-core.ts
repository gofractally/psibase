// What the dock's service worker (sw.ts) decides, without a worker: which
// requests it answers and from where, and the manifest as it sends it.
// README, "Installed as an app".

import listed from "../../site-settings/_routes?raw";

/** One file of the shell and what its content hashes to (made at build time: vite.config.mts). */
export type Entry = { url: string; revision: string };

/** The dock's one page: every address of the dock (`/`, `/@<app>/…`) is this document. */
export const SHELL = "/index.html";
export const MANIFEST = "/manifest.webmanifest";

/**
 * WHERE AN ANSWER COMES FROM.
 * - `shell`: a visit to an address of the dock: the kept page.
 * - `file`: one of the shell's own files, as built: kept, never asked for again (a new build is a new worker).
 * - `manifest`: the kept manifest, with the network's name and the person's scheme written in.
 * - `library`: the network's shared scripts (`/common/*.js`): THE NETWORK FIRST, as without a worker; the copy of
 *   the last answer only when the network cannot be reached, so that the shell can open and say so. NOT the script
 *   of a person's preferences (`/common/preferences.js`), nor anything named for preferences or settings: what it
 *   says is one person's, by the cookie, so it is `pass` and is never kept; with no network the page goes without
 *   it and takes the device's scheme.
 * - `pass`: everything else. The worker does not touch it: not who is signed in, not a query, not a transaction,
 *   nothing under `/proxy/`, nothing that is not a GET, nothing of another origin. NOTHING OF IT IS EVER KEPT.
 */
export type Route = "shell" | "file" | "manifest" | "library" | "pass";

export type Asked = { method: string; url: string; mode?: string };

/**
 * THE PATHS THE DOCK'S SITE LISTS AS ITS ROUTES WHATEVER THEIR ENDING: the lines of the site's own setting
 * (site-settings/_routes, `/@`: every place of an app in the dock, `/@auth-multi/new.html`), THE VERY FILE THE NODE
 * READS, taken in when the worker is built (package.json: the folder is a source of the build). So the worker and
 * the node cannot list different paths.
 */
export const ROUTES: readonly string[] = listed.split("\n").map((line) => line.replace(/\r$/, "")).filter((line) => line !== "");

/**
 * A path as the site has it, which is what a line of `_routes` is held to (packages/user/Ipfs/SITES.md): `/` and its
 * names, each once, percent-decoded AS THE NODE DECODES (every `%XX` is that byte, and bytes that are no text are
 * U+FFFD; nothing is refused).
 */
const sitePath = (path: string): string => {
    const decoded = path.replace(/(?:%[0-9a-fA-F]{2})+/g, (run) => new TextDecoder().decode(Uint8Array.from(run.slice(1).split("%"), (hex) => parseInt(hex, 16))));
    return `/${decoded.split("/").filter((name) => name !== "").join("/")}`;
};

/**
 * A PATH THE NODE ANSWERS WITH THE DOCK'S PAGE where it names no file of the site (the site is a single page:
 * site-settings/_spa): one whose last name has no ending, and one that BEGINS WITH A LINE OF `ROUTES` whatever its
 * ending (gofractally/psibase#2740: an app's place that ends like a file, loaded by itself, was "Not found"). A
 * file of the shell is still the file. The worker and the node must answer alike for every address the dock
 * writes: a difference is an address that opens for the person who has the worker and for nobody they send it to.
 */
const isPagePath = (path: string, kept: ReadonlySet<string>) =>
    !path.slice(path.lastIndexOf("/") + 1).includes(".") || (!kept.has(path) && ROUTES.some((prefix) => sitePath(path).startsWith(prefix)));

/** A shared script whose answer is one person's (by the cookie): never the worker's to answer or keep. */
const ONE_PERSONS = /preferences|settings/i;

export const routeOf = (asked: Asked, origin: string, kept: ReadonlySet<string>): Route => {
    if (asked.method !== "GET") return "pass";
    let url: URL;
    try {
        url = new URL(asked.url);
    } catch {
        return "pass";
    }
    if (url.origin !== origin) return "pass";
    const path = url.pathname;
    // What every host answers under these is the node's or another service's, never the dock's page.
    const nodes = path.startsWith("/common/") || path.startsWith("/proxy/");
    if (path === MANIFEST) return "manifest";
    if (asked.mode === "navigate") {
        if (nodes) return "pass";
        if (path === SHELL || isPagePath(path, kept)) return "shell";
        return kept.has(path) ? "file" : "pass";
    }
    // (A file of the shell is asked for by its plain name; with a query it is somebody's own question.)
    if (kept.has(path) && !url.search) return "file";
    if (path.startsWith("/common/") && /\.m?js$/.test(path) && !url.search && !ONE_PERSONS.test(path)) return "library";
    return "pass";
};

/** What the dock's page told the worker, for the manifest: the network's name as the bar has it, and the scheme in use. */
export type Meta = { name?: string; scheme?: "dark" | "light" };

/** The bar's colour in each scheme (dock.css `--bar`): what the window's frame and the launch screen take. */
export const BAR = { dark: "#151923", light: "#ffffff" } as const;

export const MAX_NAME = 45;
/** A launcher shows about this many letters under an icon. */
export const MAX_SHORT = 12;

/** What the page said, held to what a manifest may carry: a short line of text, one of two schemes. */
export const cleanMeta = (said: unknown): Meta => {
    const m = (said ?? {}) as { name?: unknown; scheme?: unknown };
    const name = typeof m.name === "string" ? m.name.replace(/\p{Cc}/gu, " ").trim().slice(0, MAX_NAME) : "";
    return { ...(name ? { name } : {}), ...(m.scheme === "dark" || m.scheme === "light" ? { scheme: m.scheme } : {}) };
};

/**
 * THE MANIFEST AS SENT: the file as built, with the network's own name (the file says "Home": a build does not
 * know which network it will be installed on) and the bar's colour in the person's scheme. Nothing else changes:
 * the id, the start, the scope and the icons are the file's.
 */
export const personalise = (manifest: Record<string, unknown>, meta: Meta): Record<string, unknown> => {
    const made = { ...manifest };
    if (meta.name) {
        made.name = meta.name;
        // (A name too long for a launcher has no short form of the dock's making: the launcher cuts it itself.)
        if (meta.name.length <= MAX_SHORT) made.short_name = meta.name;
        else delete made.short_name;
    }
    if (meta.scheme) {
        made.theme_color = BAR[meta.scheme];
        made.background_color = BAR[meta.scheme];
    }
    return made;
};

// THE WORKER'S CACHES ARE NOT FILED BY NETWORK (by-network.ts). They hold the dock's own build (its files, named by
// the hash of their content, and replaced by whichever build the node serves), the node's shared scripts as last
// answered (read only when the network cannot be reached), and the name and scheme the page told for the manifest.
// Nothing in them is an account's or something a person arranged: a chain that comes to answer under this host
// serves its own build, and the page tells the worker its own name.

/** The name of the cache of one build of the shell. */
export const SHELL_PREFIX = "home-shell-";
export const shellCache = (version: string) => `${SHELL_PREFIX}${version}`;
/** The last answers of the network's shared scripts: read only when the network cannot be reached. */
export const LIBRARY_CACHE = "home-library";
/** What the page told the worker (`Meta`). */
export const META_CACHE = "home-meta";
export const META_KEY = "/__home-meta";
/** The name of the build that was fetched last (written when a build has all its files): the one a waiting worker holds. */
export const LATEST_KEY = "/__home-latest";

/**
 * Whether what is asked could be a file of ANOTHER build of the shell: a script or a style under `/assets/`, named by
 * the hash of its content. While a newer build waits, a page of that build asks for these, and they are answered
 * from that build's cache (sw.ts `newer`): the node may hold a still newer build by then, without these names.
 */
export const ofABuild = (asked: Asked, origin: string) => {
    if (asked.method !== "GET") return false;
    try {
        const url = new URL(asked.url);
        return url.origin === origin && !url.search && url.pathname.startsWith("/assets/");
    } catch {
        return false;
    }
};

/** The caches of builds that are not this one: removed when this build takes over. */
export const stale = (names: readonly string[], version: string) => names.filter((name) => name.startsWith(SHELL_PREFIX) && name !== shellCache(version));
