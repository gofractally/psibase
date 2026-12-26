// Remember successful routes for *offline display only*. A route starts
// with a confirmed login, then zero or more supervisor-confirmed roles.
// It contains no key material, tokens, privileges, session or proposed roles.
// Neither authentication nor an online role can be restored from this file.
import { isAccountName } from "../../../../shared-ui/lib/account-form.ts";
import { launchable } from "./offline-protocol";
import { MAX_PATH } from "./roles-core";

const key = "home.offline.logins.v1";
const legacyGame = "home.offline.cryptopoly.v1";
const legacyIDE = "home.offline.pside.v1";
export type OfflineApp = { app: string; name: string };
type Registration = OfflineApp & { login: string; account: string };
type Store = Pick<Storage, "getItem" | "setItem" | "removeItem">;
type Logins = { paths: string[][]; active: string[] | null; apps: Registration[] };
export type KeyState = Record<string, "usable" | "unknown" | "removed">;
const same = (a: string[], b: string[]) => a.join("/") === b.join("/");
const starts = (path: string[], prefix: string[]) => prefix.every((name, i) => path[i] === name);
const valid = (path: unknown): path is string[] =>
    Array.isArray(path) && path.length > 0 && path.length <= MAX_PATH + 1 &&
    path.every(isAccountName) && new Set(path).size === path.length;
const empty = (): Logins => ({ paths: [], active: null, apps: [] });

function read(db: Store): Logins {
    const saved = db.getItem(key);
    if (!saved) return empty();
    try {
        const { paths, active, apps, ready } = JSON.parse(saved);
        if (!Array.isArray(paths) || !paths.every(valid)) return empty();
        const ids = new Set(paths.map((p) => p.join("/")));
        if (ids.size !== paths.length || paths.some((p) => !ids.has(p[0]))) return empty();
        const entries: Registration[] = [];
        if (Array.isArray(apps)) {
            for (const item of apps) {
                if (!item || !launchable(item.app) || typeof item.name !== "string" || !item.name || item.name.length > 40) continue;
                const { login, account, app, name } = item;
                if (!paths.some((p) => p[0] === login && p.at(-1) === account)) continue;
                if (!entries.some((r) => r.login === login && r.account === account && r.app === app))
                    entries.push({ login, account, app, name });
            }
        } else if (Array.isArray(ready)) {
            // Older copies recorded only the signer's game readiness.
            for (const login of ready) if (isAccountName(login) && ids.has(login))
                entries.push({ login, account: login, app: "cryptopoly", name: "Cryptopoly" });
        }
        return { paths, active: valid(active) && ids.has(active.join("/")) ? active : null, apps: entries };
    } catch {
        return empty();
    }
}

export function offlineLogins(storage: () => Store) {
    const listeners = new Set<() => void>();
    // An offline choice belongs to this page. Never promote it to the last
    // successful online login, including on a cold start after signing out.
    let choice: string[] | undefined;
    const refresh = () => { for (const fn of listeners) fn(); };
    const changed = (event: StorageEvent) => {
        if (!event.key || event.key === key || event.key === legacyGame || event.key === legacyIDE) {
            choice = undefined;
            refresh();
        }
    };
    const change = (edit: (state: Logins) => void) => {
        try {
            const db = storage();
            const state = read(db);
            const before = JSON.stringify(state);
            edit(state);
            const next = JSON.stringify(state);
            if (before !== next || (!db.getItem(key) && (db.getItem(legacyGame) || db.getItem(legacyIDE)))) db.setItem(key, next);
            if (db.getItem(key)) {
                db.removeItem(legacyGame);
                db.removeItem(legacyIDE);
            }
        } catch {
            // A private browser or full disk cannot prevent a real sign-in.
        }
        refresh();
    };
    const snapshot = () => {
        try {
            const db = storage();
            const { paths, active, apps } = read(db);
            const selected = (choice && paths.find((p) => same(p, choice!))) || active;
            const account = selected?.at(-1) ?? null;
            const available: OfflineApp[] = apps
                .filter((r) => r.login === selected?.[0] && r.account === account)
                .map(({ app, name }) => ({ app, name }));
            // An upgrade in airplane mode can still use a legacy local copy
            // as a guest. Never infer a profile from a readiness bit.
            if (!db.getItem(key)) {
                if (db.getItem(legacyGame) === "1") available.push({ app: "cryptopoly", name: "Cryptopoly" });
                if (db.getItem(legacyIDE) === "1") available.push({ app: "pside", name: "PsiDE" });
            }
            return { paths, selected, account, apps: available };
        } catch {
            return { paths: [], selected: null, account: null, apps: [] };
        }
    };
    const drop = (state: Logins, match: (path: string[]) => boolean) => {
        state.paths = state.paths.filter((p) => !match(p));
        state.apps = state.apps.filter((r) => state.paths.some((p) => p[0] === r.login && p.at(-1) === r.account));
        // Losing one signer or role never costs a second confirmed route.
        const remaining = (old: string[]) => state.paths.find((p) => p.at(-1) === old.at(-1));
        if (state.active && match(state.active)) state.active = remaining(state.active) ?? null;
        if (choice && match(choice)) choice = remaining(choice);
    };
    return {
        snapshot,
        listen(fn: () => void) {
            listeners.add(fn);
            if (listeners.size === 1) window.addEventListener("storage", changed);
            return () => {
                listeners.delete(fn);
                if (!listeners.size) window.removeEventListener("storage", changed);
            };
        },
        select(path: string[]) {
            const found = snapshot().paths.find((p) => same(p, path));
            if (!found) return;
            choice = found;
            refresh();
        },
        login(person: string | null | undefined) {
            if (person === undefined) return; // Unreachable, not signed out.
            choice = undefined;
            change((state) => {
                // The existing IDE has one device-wide project workspace.
                if (!person || person !== state.active?.[0]) state.apps = state.apps.filter((r) => r.app !== "pside");
                state.active = person && isAccountName(person) ? [person] : null;
                if (state.active) state.paths = [state.active, ...state.paths.filter((p) => !same(p, state.active!))];
            });
        },
        // Only after Home's normal roles-use confirmation. Never take these
        // values from a child frame or the sessionStorage reload hint.
        confirmed(person: string, roles: string[]) {
            const path = [person, ...roles];
            if (!valid(path)) return;
            change((state) => {
                if (state.active?.[0] !== person) return;
                state.active = path;
                state.paths = [path, ...state.paths.filter((p) => !same(p, path))];
            });
        },
        forget(path: string[]) {
            if (valid(path)) change((state) => drop(state, (p) => starts(p, path)));
        },
        // Only a greeted, installed frame can reach this method. Scope
        // readiness to the login and the effective identity it actually saw.
        register(login: string, account: string | null, item: OfflineApp, ready: boolean) {
            if (!launchable(item.app) || !account) return;
            change((state) => {
                if (state.active?.[0] !== login || state.active.at(-1) !== account) return;
                state.apps = state.apps.filter((r) => r.app !== item.app || r.login !== login || r.account !== account);
                if (ready) state.apps.push({ login, account, app: item.app, name: item.name.trim().slice(0, 40) || item.app });
            });
        },
        // Only the App Store's successful installed list can revoke a
        // shortcut for an entire login. A cache miss affects one entry.
        installed(login: string, apps: OfflineApp[]) {
            change((state) => {
                state.apps = state.apps.filter((r) => r.login !== login || apps.some((a) => a.app === r.app));
                for (const r of state.apps) if (r.login === login)
                    r.name = apps.find((a) => a.app === r.app)?.name.trim().slice(0, 40) || r.app;
            });
        },
        missing(app: string, selected: string[] | null) {
            if (!selected) {
                try {
                    if (app === "pside") storage().removeItem(legacyIDE);
                    if (app === "cryptopoly") storage().removeItem(legacyGame);
                } catch {
                    // No persistent storage.
                }
                return refresh();
            }
            change((state) => {
                state.apps = state.apps.filter((r) => r.app !== app || r.login !== selected[0] || r.account !== selected.at(-1));
            });
        },
        // Apply only explicit removals. An unanswered query, locked store,
        // disconnected browser, or incomplete list is not proof of loss.
        async reconcile(query: () => Promise<KeyState>) {
            try {
                const before = storage().getItem(key);
                if (!before) return;
                const statuses = await query();
                if (storage().getItem(key) !== before) return;
                const gone = new Set(Object.keys(statuses).filter((name) => statuses[name] === "removed"));
                if (gone.size) change((state) => drop(state, (p) => gone.has(p[0])));
            } catch {
                // Leave the last successful paths alone while offline.
            }
        },
    };
}

export const offline = offlineLogins(() => localStorage);
export const rememberOfflineAccount = offline.login;
