import { accountNamePattern } from "../../../../shared-ui/lib/account-form";

import { access, backgroundApps, consent, decide, never, reasonValid, status, type Access, type Decision, type Privacy } from "./peer-privacy";
import type { openPrivacy } from "./peer-preferences";

type Frame = { app: string; id: number };
type Approval = { app: string; reason: string; user: string; signal: AbortSignal };
type Result = Decision | "unavailable";
type Context = {
    user(): string | null;
    apps(): string[];
    front(frame: Frame): boolean;
    contact(account: string): Promise<boolean>;
    ask(request: Approval): Promise<Decision>;
    settings(): void;
    refresh(user: string, apps: string[]): void;
    flush(user: string, app: string): void;
    changed(): void;
    reset(): void;
    connect: typeof openPrivacy;
};

export function peerPermission(context: Context) {
    let chain = "", owner = "";
    let store: ReturnType<typeof openPrivacy> | undefined;
    let p: Privacy | undefined;
    let dialog: { id: number; stop: AbortController } | undefined;
    let unavailable = false;
    let paused = false;
    const current = () => !paused && !!owner && owner === context.user();
    const valid = (app: string) => current() && !!p && context.apps().includes(app);
    const approved = () => current() && p ? backgroundApps(p, context.apps()) : [];
    const legacyWake = (app: string) => current() && !!p && !p.apps.has(app);
    const advertise = () => {
        if (owner && owner === context.user()) context.refresh(owner, approved());
    };
    const cancel = () => {
        dialog?.stop.abort();
        dialog = undefined;
    };
    const clear = () => {
        cancel();
        store?.close();
        store = undefined;
        p = undefined;
        chain = owner = "";
        unavailable = false;
        context.reset();
    };
    const change = (next: string) => {
        const user = context.user();
        if (chain === next && owner === user && store) return advertise();
        clear();
        if (!next || !user) return;
        owner = user;
        chain = next;
        const db = context.connect(next, user, (rules) => {
            if (db !== store) return;
            p = rules;
            unavailable = !rules;
            if (!rules) {
                cancel();
                context.reset();
            }
            advertise();
            context.changed();
        });
        store = db;
    };
    const rule = (app: string, account: string, known: boolean): Access =>
        current() && p ? access(p, app, account, known, account === owner) : never;
    const permission = async (app: string, account: string, listening?: () => boolean) => {
        const granted = () => valid(app) && !!p && (status(p, app) === "allowed" || !!listening?.());
        if (!granted() || !accountNamePattern.test(account) || p?.people.get(account)?.blocked) return never;
        const db = store;
        const known = account === owner || await context.contact(account);
        if (db !== store || !granted()) return never;
        const rights = rule(app, account, known);
        // Only the trusted Home → Supervisor grant carries this classification.
        // A public opt-in authorizes receipt but never promotes a stranger.
        return rights.receive ? { ...rights, contact: known } : never;
    };
    const edit = async (change: (rules: Privacy) => void) => {
        if (!current() || !store || !p) throw new Error("Privacy settings unavailable.");
        const db = store;
        await db.edit(rules => {
            if (store !== db || !current()) throw new Error("Account changed.");
            change(rules);
        });
    };
    const still = (frame: Frame) => valid(frame.app) && context.front(frame);
    const ask = async (frame: Frame, reason: unknown): Promise<Result> => {
        const { app, id } = frame;
        if (!still(frame) || !p || !reasonValid(reason)) return "unavailable";
        const answer = consent(p, app, reason);
        if (answer !== "prompt") return answer;
        if (dialog) return "unavailable";
        const stop = new AbortController();
        dialog = { id, stop };
        try {
            const decision = await context.ask({ app, user: owner, reason, signal: stop.signal });
            if (stop.signal.aborted || !still(frame)) return "unavailable";
            await edit(rules => {
                if (stop.signal.aborted || !still(frame)) throw new Error("Page closed.");
                decide(rules, app, reason, decision);
            });
            return decision;
        } finally {
            if (dialog?.stop === stop) dialog = undefined;
        }
    };
    const fetching = new Set<number>();
    const fetch = async (frame: Frame, account: unknown, cid: unknown, get: (user: string, app: string, account: string, cid: Uint8Array) => Promise<Uint8Array | undefined>) => {
        if (typeof account !== "string" || !accountNamePattern.test(account) || !(cid instanceof Uint8Array)
            || cid.byteLength !== 36 || cid[0] !== 1 || cid[1] !== 85 || cid[2] !== 18 || cid[3] !== 32 || fetching.has(frame.id)) return;
        const db = store;
        const allowed = () => db === store && still(frame) && !!p && status(p, frame.app) === "allowed";
        if (!allowed()) return;
        fetching.add(frame.id);
        try {
            if (!(await permission(frame.app, account)).receive || !allowed()) return;
            const data = await get(owner, frame.app, account, cid);
            if (data && allowed() && (await permission(frame.app, account)).receive && allowed()) return data;
        } finally {
            fetching.delete(frame.id);
        }
    };
    const message = (frame: Frame, raw: unknown, reply: (result: object) => void) => {
        const m = raw as { dock?: unknown; type?: unknown; op?: unknown; id?: unknown; reason?: unknown; account?: unknown } | null;
        if (!m || m.dock !== 1 || m.type !== "background-access") return false;
        if (typeof m.id !== "number" || !Number.isSafeInteger(m.id)) return true;
        const db = store;
        const { app } = frame;
        const finish = (state: Result, receipts = false) => {
            const ok = db === store && valid(app);
            reply({ dock: 1, type: "background-access-reply", id: m.id, status: ok ? state : "unavailable", receipts: ok && receipts });
        };
        if (!valid(app) || !p) return finish("unavailable"), true;
        const state = status(p, app);
        if (m.op === "status") {
            if (state === "allowed" && typeof m.account === "string")
                void permission(app, m.account).then((rights) => {
                    const result = p ? status(p, app) : "unavailable";
                    finish(result, result === "allowed" && rights.receipts);
                }, () => finish("unavailable"));
            else finish(state);
        } else if (m.op === "settings" && still(frame)) {
            finish(state);
            context.settings();
        } else if (m.op === "request") {
            void ask(frame, m.reason).then((value) => finish(value), () => finish("unavailable"));
        } else if (m.op === "flush") {
            if (state === "allowed") context.flush(owner, app);
            finish(state);
        } else finish("unavailable");
        return true;
    };
    return {
        edit, fetch, message, rule, permission, approved, advertise, legacyWake, clear, change,
        ready: () => current() ? p : undefined,
        failed: () => unavailable,
        refresh: () => store?.refresh(),
        gone(id: number) { if (dialog?.id === id) cancel(); },
        pause(value: boolean) {
            if (paused === value) return;
            paused = value;
            if (paused) {
                cancel();
                context.reset();
            }
            advertise();
        },
    };
}

export type PeerPermission = ReturnType<typeof peerPermission>;
