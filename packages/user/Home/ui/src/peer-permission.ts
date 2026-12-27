import { accountNamePattern } from "../../../../shared-ui/lib/account-form";

import { access, backgroundApps, consent, decide, never, reasonValid, status, type Access, type Decision, type Privacy } from "./peer-privacy";
import type { openPrivacy } from "./peer-preferences";

type Frame = { app: string; id: number };
type Approval = { app: string; reason: string; user: string; signal: AbortSignal; retain?: boolean };
type Result = Decision | "unavailable";
type Context = {
    user(): string | null;
    apps(): string[];
    present(frame: Frame): boolean;
    front(frame: Frame): boolean;
    hidden(frame: Frame): boolean;
    mention(app: string, account: string): void;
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
    const stateOf = (app: string): { status: Result; retained: boolean } => {
        if (!valid(app) || !p) return { status: "unavailable", retained: false };
        const decision = status(p, app);
        return { status: decision, retained: decision === "allowed" && p.apps.get(app)?.retain === true };
    };
    const legacyWake = (app: string) => current() && !!p && !p.apps.has(app);
    const advertise = () => {
        if (owner && owner === context.user()) context.refresh(owner, approved());
    };
    const cancel = () => {
        dialog?.stop.abort();
        dialog = undefined;
    };
    const pendingNotices = new Set<string>();
    const lastNotice = new Map<string, number>();
    const clear = () => {
        pendingNotices.clear();
        lastNotice.clear();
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
    const ask = async (frame: Frame, reason: unknown, retain = false): Promise<Result> => {
        const { app, id } = frame;
        if (!still(frame) || !p || !reasonValid(reason)) return "unavailable";
        const answer = consent(p, app, reason);
        // A grant to the plugin never authorizes launching the page. Upgrading
        // requires a separate visible prompt. Refusals cannot be reset by the page.
        const upgrade = answer === "allowed" && retain && p.apps.get(app)?.retain === undefined;
        if (!upgrade && answer !== "prompt") return answer;
        if (dialog) return "unavailable";
        const stop = new AbortController();
        dialog = { id, stop };
        try {
            const decision = await context.ask({ app, user: owner, reason, signal: stop.signal, retain });
            if (stop.signal.aborted || !still(frame)) return "unavailable";
            await edit(rules => {
                if (stop.signal.aborted || !still(frame)) throw new Error("Page closed.");
                if (upgrade) {
                    const existing = rules.apps.get(app);
                    if (existing?.decision !== "allowed" || existing.retain !== undefined) throw new Error("The permission request has changed.");
                    if (decision !== "ask") {
                        existing.retain = decision === "allowed";
                        if (existing.retain) existing.reason = reason.trim();
                    }
                } else {
                    decide(rules, app, reason, decision);
                    if (retain && decision !== "ask") rules.apps.get(app)!.retain = decision === "allowed";
                }
            });
            return decision;
        } finally {
            if (dialog?.stop === stop) dialog = undefined;
        }
    };
    // An app reports only the account behind a mention. Home chooses the title
    // and wording, and never tells the app about notification delivery.
    const mention = async (frame: Frame, account: unknown) => {
        const { app } = frame;
        const db = store;
        const active = () => db === store && stateOf(app).retained && context.hidden(frame);
        if (typeof account !== "string" || account === owner || !active() || pendingNotices.has(app)) return;
        const previous = lastNotice.get(app);
        if (previous !== undefined && performance.now() - previous < 3000) return;
        pendingNotices.add(app);
        try {
            const rights = await permission(app, account);
            if (!rights.receive || !rights.notify || !active()) return;
            if (!rule(app, account, rights.contact === true).notify) return;
            lastNotice.set(app, performance.now());
            context.mention(app, account);
        } finally {
            if (db === store) pendingNotices.delete(app);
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
        const m = raw as { dock?: unknown; type?: unknown; op?: unknown; id?: unknown; reason?: unknown; account?: unknown; retain?: unknown } | null;
        if (!m || m.dock !== 1 || m.type !== "background-access") return false;
        if (typeof m.id !== "number" || !Number.isSafeInteger(m.id)) return true;
        const db = store;
        const { app } = frame;
        const finish = (state: Result, receipts = false) => {
            const ok = db === store && valid(app);
            reply({ dock: 1, type: "background-access-reply", id: m.id, status: ok ? state : "unavailable", receipts: ok && receipts, retained: ok && stateOf(app).retained });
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
            if (m.retain !== undefined && typeof m.retain !== "boolean") finish("unavailable");
            else void ask(frame, m.reason, m.retain === true).then((value) => finish(value), () => finish("unavailable"));
        } else if (m.op === "release") {
            if (!context.present(frame)) finish("unavailable");
            else if (!stateOf(app).retained) finish(state);
            else void edit(rules => {
                if (!context.present(frame) || !valid(app)) throw new Error("Page closed.");
                const entry = rules.apps.get(app);
                if (entry?.retain && entry.decision === "allowed") delete entry.retain;
            }).then(() => finish(stateOf(app).status), () => finish("unavailable"));
        } else if (m.op === "mention") {
            finish(state);
            void mention(frame, m.account).catch(() => {});
        } else if (m.op === "flush") {
            if (state === "allowed") context.flush(owner, app);
            finish(state);
        } else finish("unavailable");
        return true;
    };
    return {
        edit, fetch, message, rule, permission, approved, stateOf, advertise, legacyWake, clear, change,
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
