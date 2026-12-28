// Fetching ahead what an app is made of, for someone about to open it.
//
// A page asks (common-lib `getSupervisor().warm(["tokens"])`); what is done,
// and whether anything is, is decided here.
//
// WHO. Only someone signed in to an account. Nothing is ever fetched ahead
// for a visitor: a page anyone can open must not be able to make browsers
// ask the network for megabytes. Four things hold that:
//   - only the network's home page may ask, and it asks only once the node
//     has told it someone is signed in (it has no supervisor frame for a
//     visitor at all). Any other page, the sign-in page included, is
//     answered "not asked by a page that may";
//   - this browser holds the session a passkey sign-in made (the session a
//     sign-up runs under before its account exists is not that one);
//   - the supervisor finds, from the accounts plugin and not from the page,
//     that an account is signed in on the page that asks
//     (Supervisor.signedIn);
//   - the lists and the files are asked for with the browser's own session
//     and nothing else, so the node itself refuses anyone it does not know.
//
// WHAT. Each app's build lists its permanent files (`/warm.json`, written
// by `warmList` in packages/vite.shared.ts): files named by their content,
// which the node answers to be kept for good. They are fetched into the
// browser's HTTP cache, where the app's page finds them without a request
// when it is opened. They are fetched as a page would fetch another site's
// file (`no-cors`): the supervisor never sees their bytes, and nothing here
// can read an app's files. From the list only paths under /assets/ of the
// app's own host are taken. The list also names the plugins the app's page
// calls first: those, and everything they need, are fetched and prepared
// by the loader as for any call (kept by plugin/file-cache.ts and
// plugin/prepared-cache.ts), and noted as that app's, so that its page
// starts with all of them at hand.
//
// HOW. When the browser is idle, at low priority, two files at a time, up
// to a total size, not on a connection that asked to save data or is slow,
// and once per app and version of its list (`warmApps`).
import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { type WarmReport, type QualifiedPluginId, siblingUrl } from "@psibase/common-lib";

import { HOME_PAGE_APP, appOfOrigin } from "./live/home-page";
import { loadGuestSession } from "./guest-session";
import { isPluginName } from "./plugin/plugin-name";

/** The most apps one request is heard for. */
export const MOST_APPS = 4;
/** The most that is fetched for one request, by the sizes the lists give. */
export const MOST_BYTES = 4_000_000;
/** The most files of one app. */
export const MOST_FILES = 32;
/** The most plugins named by one app's list. */
export const MOST_PLUGINS = 8;
/** How many files are asked for at a time. */
const AT_ONCE = 2;
/** An app that was looked at is not asked about again for this long. */
export const AGAIN_AFTER_MS = 12 * 60 * 60 * 1000;

const KEY = "psibase.warmed.v1";
/** An app's name (its host's; the service of a plugin), by the tree's one rule: packages/shared-ui/lib/account-form.ts. */
const APP = appNamePattern;
const FILE = /^\/assets\/[A-Za-z0-9._-]{1,120}$/;
/** `<service>:<plugin>`. The service is an app (`APP`); the plugin's own name is not an account's, and is held to the one rule for it (plugin/plugin-name.ts). */
const PLUGIN = /^([^:]*):([^:]*)$/;

export interface WarmList {
    files: [string, number][];
    plugins: QualifiedPluginId[];
}

/** What of a list is taken: files under /assets/ with a size, and plugin names. */
export const readList = (raw: unknown): WarmList => {
    const from = (raw ?? {}) as { files?: unknown; plugins?: unknown };
    const files: [string, number][] = [];
    for (const entry of Array.isArray(from.files) ? from.files : []) {
        if (!Array.isArray(entry)) continue;
        const [path, size] = entry as unknown[];
        if (typeof path !== "string" || !FILE.test(path)) continue;
        if (typeof size !== "number" || !Number.isFinite(size) || size < 0) continue;
        files.push([path, size]);
    }
    const plugins: QualifiedPluginId[] = [];
    for (const entry of Array.isArray(from.plugins) ? from.plugins : []) {
        const m = typeof entry === "string" ? PLUGIN.exec(entry) : null;
        if (m && APP.test(m[1]) && isPluginName(m[2])) plugins.push({ service: m[1], plugin: m[2] });
    }
    return { files: files.slice(0, MOST_FILES), plugins: plugins.slice(0, MOST_PLUGINS) };
};

/** The files of a list that fit in `room` bytes, in the list's order (what a page asks for first comes first). */
export const thatFit = (files: [string, number][], room: number): [string, number][] => {
    const taken: [string, number][] = [];
    let left = room;
    for (const file of files) {
        if (file[1] > left) continue;
        left -= file[1];
        taken.push(file);
    }
    return taken;
};

/** Why this connection is not to be used for fetching ahead, if it is not. */
export const connectionSaysNo = (
    connection: { saveData?: boolean; effectiveType?: string } | undefined,
): string | undefined => {
    if (connection?.saveData) return "the connection asks to save data";
    if (["slow-2g", "2g", "3g"].includes(connection?.effectiveType ?? "")) return "the connection is slow";
    return undefined;
};

type Warmed = Record<string, { version: string; at: number }>;
const warmed = (): Warmed => {
    try {
        return JSON.parse(window.localStorage.getItem(KEY) ?? "{}") as Warmed;
    } catch {
        return {};
    }
};
const noteWarmed = (app: string, version: string) => {
    try {
        window.localStorage.setItem(KEY, JSON.stringify({ ...warmed(), [app]: { version, at: Date.now() } }));
    } catch {
        // Only a saving: the app is looked at again.
    }
};

/** Resolves when the browser has nothing better to do. */
const idle = (): Promise<void> =>
    new Promise((resolve) => {
        const ric = (window as { requestIdleCallback?: (cb: () => void, o: { timeout: number }) => void })
            .requestIdleCallback;
        if (ric) ric(() => resolve(), { timeout: 4000 });
        else window.setTimeout(resolve, 300);
    });

const low = { priority: "low" } as RequestInit;

/** Fetches and prepares `roots` and what they need, as plugins of `app`; how many. */
export type Prepare = (app: string, roots: QualifiedPluginId[]) => Promise<number>;

const none = (app: string, skipped: string): WarmReport => ({ app, files: 0, bytes: 0, plugins: 0, skipped });

/**
 * The version of each app's list, for the apps that have one: asked of
 * `sites` in one question (the hash of each app's /warm.json as stored).
 * Nothing if the question could not be asked.
 */
const listVersions = async (apps: string[]): Promise<Map<string, string> | undefined> => {
    try {
        const url = siblingUrl(null, "sites", "/graphql");
        const query = `query { ${apps
            .map((app, i) => `a${i}: getContentAt(account: "${app}", path: "/warm.json") { contentHash }`)
            .join(" ")} }`;
        // As the session this browser holds for the network, like the
        // files themselves: a visitor's browser is answered 401.
        const res = await fetch(url, {
            ...low,
            method: "POST",
            credentials: "include",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ query }),
        });
        if (!res.ok) return undefined;
        const answer = (await res.json()) as { data?: Record<string, { contentHash?: string } | null> };
        if (!answer.data) return undefined;
        const versions = new Map<string, string>();
        apps.forEach((app, i) => {
            const hash = answer.data![`a${i}`]?.contentHash;
            if (typeof hash === "string" && hash) versions.set(app, hash);
        });
        return versions;
    } catch {
        return undefined;
    }
};

/** One app whose list is new to this browser: the list, its files, its plugins. `room` is what is left of the size allowed. */
const warmApp = async (app: string, version: string, room: number, prepare: Prepare): Promise<WarmReport> => {
    await idle();
    // The list is read as the session this browser holds for the network:
    // without one the node answers 401, and nothing follows.
    const res = await fetch(siblingUrl(null, app, "/warm.json"), { ...low, credentials: "include" });
    if (!res.ok) return none(app, `its list was refused (${res.status})`);
    const list = readList(await res.json().catch(() => undefined));
    const files = thatFit(list.files, room);
    let bytes = 0;
    let fetched = 0;
    const queue = [...files];
    const worker = async () => {
        for (let next = queue.shift(); next; next = queue.shift()) {
            await idle();
            try {
                // As any page may fetch another site's file: with the
                // browser's session, and unreadable here.
                const got = await fetch(siblingUrl(null, app, next[0]), {
                    ...low,
                    mode: "no-cors",
                    credentials: "include",
                });
                await got.arrayBuffer().catch(() => undefined);
                fetched += 1;
                bytes += next[1];
            } catch {
                // Only a saving.
            }
        }
    };
    await Promise.all(Array.from({ length: AT_ONCE }, worker));
    let plugins = 0;
    if (list.plugins.length > 0) {
        await idle();
        plugins = await prepare(app, list.plugins).catch(() => 0);
    }
    noteWarmed(app, version);
    return {
        app,
        files: fetched,
        bytes,
        plugins,
        ...(files.length < list.files.length ? { skipped: "some files were over the size allowed" } : {}),
    };
};

/** The apps a request names: host names, each once, no more than MOST_APPS. */
export const namedApps = (asked: unknown): string[] =>
    [...new Set(Array.isArray(asked) ? asked : [])]
        .filter((a): a is string => typeof a === "string" && APP.test(a))
        .slice(0, MOST_APPS);

/** The answer when nothing is done for any of `apps`. */
export const refused = (apps: string[], why: string): WarmReport[] => apps.map((app) => none(app, why));

/**
 * Why nothing is fetched ahead for a request from `callerOrigin`, before
 * the accounts plugin is even asked: the page is not the home page,
 * this browser holds no sign-in, or the connection is not to be used.
 */
export const whyNot = async (callerOrigin: string): Promise<string | undefined> => {
    const caller = await appOfOrigin(callerOrigin);
    if (caller !== HOME_PAGE_APP) return "not asked by a page that may";
    if (!loadGuestSession()) return "nobody is signed in";
    return connectionSaysNo(
        (navigator as { connection?: { saveData?: boolean; effectiveType?: string } }).connection,
    );
};

/**
 * Fetches ahead for `apps`, for the account signed in on the page that
 * asked (the caller has made sure there is one). Never throws; the answer
 * says what was done for each app.
 *
 * Which of them have a list, and whether it is the one this browser has
 * already fetched, is asked of `sites` in one question for all of them
 * (the version of each app's /warm.json): an app without a list, or whose
 * list has not changed, costs no request of its own, and neither is asked
 * about again for half a day.
 */
export const warmApps = async (apps: string[], prepare: Prepare): Promise<WarmReport[]> => {
    const before = warmed();
    const recent = (app: string) => before[app] !== undefined && Date.now() - before[app].at < AGAIN_AFTER_MS;
    const due = apps.filter((app) => !recent(app));
    await idle();
    const versions =
        due.length > 0
            ? await listVersions(due)
            : new Map<string, string>();
    const reports: WarmReport[] = [];
    let room = MOST_BYTES;
    for (const app of apps) {
        if (recent(app)) {
            reports.push(none(app, before[app].version ? "done before" : "the app has no list"));
            continue;
        }
        if (!versions) {
            reports.push(none(app, "it could not be fetched"));
            continue;
        }
        const version = versions.get(app);
        if (!version || before[app]?.version === version) {
            noteWarmed(app, version ?? "");
            reports.push(none(app, version ? "done before" : "the app has no list"));
            continue;
        }
        const report = await warmApp(app, version, room, prepare).catch(() => none(app, "it could not be fetched"));
        room -= report.bytes;
        reports.push(report);
    }
    return reports;
};
