import type { PeerPermission } from "./peer-permission";

type State = ReturnType<PeerPermission["stateOf"]>;

// Request id zero is an unsolicited update to the same page. Do not reply
// repeatedly to every account refresh or to an unrelated permissions edit.
export function accessUpdates() {
    const lastAccess = new WeakMap<object, State>();
    return (frame: object, state: State) => {
        const last = lastAccess.get(frame);
        if (last?.status === state.status && last.retained === state.retained) return;
        lastAccess.set(frame, state);
        return { type: "background-access-reply", id: 0, ...state };
    };
}

// Home owns a single page per app. A grant authorizes starting that same
// page on a fresh Home visit. This does not navigate the desk, restore an
// old link or grant any plugin, transaction or media permissions.
type Pages = {
    open(app: string): boolean;
    launch(app: string): void;
    drop(app: string): void;
    front(): string | undefined;
};

export function retainedPages(pages: Pages) {
    let approved = new Set<string>();
    const stopped = new Set<string>();
    const retiring = new Set<string>();
    const reap = () => {
        for (const app of retiring) {
            if (pages.front() === app) continue;
            retiring.delete(app);
            if (pages.open(app)) pages.drop(app);
        }
    };
    return {
        sync(apps: string[]) {
            const next = new Set(apps);
            for (const app of approved) {
                if (next.has(app)) continue;
                stopped.delete(app);
                retiring.add(app);
            }
            approved = next;
            for (const app of approved) retiring.delete(app);
            reap();
            for (const app of approved) {
                if (!stopped.has(app) && !pages.open(app)) pages.launch(app);
            }
        },
        // Closing an app in the panel must survive a network reconnect.
        // Opening it again or renewing the permission resumes that page.
        closed(app: string) {
            retiring.delete(app);
            if (approved.has(app)) stopped.add(app);
        },
        seen() {
            const front = pages.front();
            if (front) stopped.delete(front);
            reap();
        },
        clear() {
            approved.clear();
            stopped.clear();
            retiring.clear();
        },
    };
}
