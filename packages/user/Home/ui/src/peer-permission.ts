import { mentionGroups, mentionKey, type MentionSummary } from "./mention-groups";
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
    mention(item: MentionSummary): void;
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
        trim();
        if (owner && owner === context.user()) context.refresh(owner, approved());
    };
    const cancel = () => {
        dialog?.stop.abort();
        dialog = undefined;
    };
    const pending = new Set<{ frame: Frame; group: Uint8Array; account: string }>();
    const sources = new Map<string, Frame>();
    const groups = mentionGroups(item => {
        const frame = sources.get(item.app);
        if (item.count && (!frame || !stateOf(item.app).retained || !context.present(frame))) {
            groups.clear(item.app, item.group);
            return;
        }
        context.mention(item);
    });
    const dropNotices = (app?: string) => {
        for (const job of pending) if (app === undefined || job.frame.app === app) pending.delete(job);
        groups.drop(app);
        if (app === undefined) sources.clear();
        else sources.delete(app);
    };
    const trim = (changedContact?: string) => {
        for (const app of sources.keys()) if (!stateOf(app).retained) dropNotices(app);
        for (const job of pending) {
            if (job.account === changedContact || !stateOf(job.frame.app).retained || p?.quiet) pending.delete(job);
        }
        groups.filter((app, account, known) => {
            const rights = rule(app, account, account === changedContact ? false : known);
            return rights.receive && rights.notify;
        });
    };
    const clear = () => {
        dropNotices();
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
            const switched = p?.desktop !== rules?.desktop;
            p = rules;
            if (switched || !rules) dropNotices();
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
    // An app supplies an opaque conversation key and an author, never OS
    // wording. The reply acknowledges the request without revealing delivery.
    const mention = async (frame: Frame, account: unknown, group: unknown) => {
        const { app } = frame;
        const active = () => stateOf(app).retained && context.hidden(frame);
        if (!mentionKey(group) || typeof account !== "string" || !accountNamePattern.test(account)
            || account === owner || !active() || pending.size >= 512 || p?.quiet) return;
        if (pending.size >= 256 && Array.from(pending).filter(t => t.frame.app === app).length >= 256) return;
        const job = { frame, account, group: group.slice() };
        pending.add(job);
        try {
            const rights = await permission(app, account);
            if (!pending.has(job) || !rights.receive || !rights.notify || !active()) return;
            const known = rights.contact === true;
            const latest = rule(app, account, known);
            if (!latest.receive || !latest.notify) return;
            sources.set(app, frame);
            groups.add(app, job.group, account, known);
        } finally {
            pending.delete(job);
        }
    };
    const dismiss = (frame: Frame, group: unknown, account: unknown) => {
        if (!context.present(frame) || !mentionKey(group)) return;
        if (account !== undefined && (typeof account !== "string" || !accountNamePattern.test(account))) return;
        for (const job of pending) {
            if (job.frame.id === frame.id && job.frame.app === frame.app && (account === undefined || job.account === account)
                && job.group.every((byte, i) => group[i] === byte)) pending.delete(job);
        }
        groups.clear(frame.app, group, account);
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
        const m = raw as { dock?: unknown; type?: unknown; op?: unknown; id?: unknown; reason?: unknown; group?: unknown; account?: unknown; retain?: unknown } | null;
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
            void mention(frame, m.account, m.group).catch(() => {});
        } else if (m.op === "mention-clear") {
            finish(state);
            dismiss(frame, m.group, m.account);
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
        contactChanged: (account: string) => trim(account),
        dropNotices,
        gone(id: number) {
            if (dialog?.id === id) cancel();
            for (const job of pending) if (job.frame.id === id) pending.delete(job);
            for (const [app, frame] of sources) if (frame.id === id) dropNotices(app);
        },
        pause(value: boolean) {
            if (paused === value) return;
            paused = value;
            if (paused) {
                dropNotices();
                cancel();
                context.reset();
            }
            advertise();
        },
    };
}

export type PeerPermission = ReturnType<typeof peerPermission>;
