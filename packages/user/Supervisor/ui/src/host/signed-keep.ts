// THE PERSON'S TWO SETTINGS OF THE LOG, CHANGED THROUGH AN APP THEY GAVE LEAVE, AND HOME'S QUESTION BEFORE A LIMIT IS LOWERED.
//
// How long a transaction is kept and how much space the records may use are the person's settings, the account's
// own on this network in this browser (signed-rows.ts `SignedKeep`). An app that has leave to read the log
// (./signed-reader.ts) shows them and asks for a change (`keep: { keepDays, quota }` in its `signed` request). What
// this file decides is WHEN A CHANGE IS TAKEN AT ONCE AND WHEN THE PERSON IS ASKED:
//
//   NO LEAVE         as for a reading: `no-leave`, and nothing changes.
//   ABOVE THE MOST   a space above what may be set here (`TAB_CEILING` where not everything is kept; "no limit" is
//                    above it) is refused. (What the most is, `space` says: `ceiling`.)
//   NEITHER LIMIT IS LOWERED (0, no limit, counts as the highest): taken at once and nobody is asked. Nothing is
//                    removed by it, then or later, that the settings before it would not have removed; and nothing
//                    is removed at that moment.
//   A LIMIT IS LOWERED: put to the person by Home, ALWAYS, with what it removes today, which may be nothing: seven
//                    days set today removes tomorrow what is six days old now. The frame tells Home, on the channel
//                    of the page that asked, `{ kind: "dock-signed-keep", session, ask, app, account, was, asked,
//                    removes }` and the page's request WAITS. Home draws its own question (the words are Home's) and
//                    answers on that channel: `signed-keep-yes` or `signed-keep-no` (./signed-dock.ts).
//                    AT A YES the figures are worked out again: if more would go than Home showed, the person is
//                    asked again with the new figures (a new `ask`); otherwise the settings are written and applied.
//                    A NO, a question up `KEEP_UP_MS` with no answer, or its page's channel closing: refused, and
//                    nothing changes. After a no, for `KEEP_AGAIN_MS`, a change from that app for that account is
//                    refused at once and nobody is asked. ONE QUESTION AT A TIME for an account and app: a second
//                    change while one is up is refused at once.
//   NOBODY TO ASK    a page Home does not carry: a lowering is refused.
//
// `keepSigned` is given the store and the question; `keepAsks` holds the questions that are up in one frame.
import type { AskDeps } from "./signed-ask";
import { NO_LEAVE, type SignedSpaceAnswer, type SpaceDeps, spaceWire } from "./signed-reader";
import { type SignedKeep, type SignedRemoves, TAB_CEILING, defaultKeep } from "./signed-rows";

/** After a no, how long a change from that app for that account is refused without asking (ms). */
export const KEEP_AGAIN_MS = 60_000;
/** How long a question stays up with no answer (ms). After it the change is refused. */
export const KEEP_UP_MS = 5 * 60_000;

/** What Home is told: which app asks, for which account, the settings that hold, those asked for, and what they would remove today. */
export type DockSignedKeep = { kind: "dock-signed-keep"; session: number; ask: number; app: string; account: string; was: SignedKeep; asked: SignedKeep; removes: SignedRemoves };
export type DockSignedKeepOver = { kind: "dock-signed-keep-over"; session: number; ask: number };

/** How a question ended, or why none was put: answered yes or no; up too long or its page gone; within the quiet after a no; one is up already; no page of Home's to ask on. */
export type KeepEnd = "yes" | "no" | "over" | "quiet" | "busy" | "nobody";

/** A limit as it ranks: 0, no limit, is the highest. */
const rank = (limit: number) => (limit === 0 ? Infinity : limit);
/** Whether `asked` lowers either limit of `was`. */
export const lowers = (was: SignedKeep, asked: SignedKeep): boolean => rank(asked.keepDays) < rank(was.keepDays) || rank(asked.quota) < rank(was.quota);
/** Whether more would go now than the person was shown. */
export const removesMore = (now: SignedRemoves, shown: SignedRemoves): boolean => now.toPruned > shown.toPruned || now.toRemembered > shown.toRemembered;
/** Whether a space is more than may be set here (`ceiling` 0: there is no such bound). No limit is more than any bound. */
export const overCeiling = (quota: number, ceiling: number): boolean => ceiling > 0 && rank(quota) > ceiling;

export type KeepDeps = SpaceDeps & {
    now(): number;
    /** Puts a lowering to the person and resolves with how that ended (`KeepEnd`). */
    ask(was: SignedKeep, asked: SignedKeep, removes: SignedRemoves): Promise<KeepEnd>;
};

/** Why a lowering was not taken: one sentence each, for the app to show. */
export const KEEP_REFUSED: Record<Exclude<KeepEnd, "yes">, string> = {
    no: "Your records are kept as they were.",
    over: "The question was not answered. Your records are kept as they were.",
    quiet: "You said no a moment ago. Try again in a minute.",
    busy: "A question about these settings is already open.",
    nobody: "Home asks you before a limit is lowered. Open this app in Home to change it.",
};
/** A space above the most that may be set here. */
export const KEEP_OVER = "A browser tab cannot be given that much space. Install the app, or run a node, to keep more.";

/** Changes the settings for a request `signedWhose` passed (./signed-reader.ts), as this file's head says. Answers the space as it then is. Never rejects. */
export const keepSigned = async (whose: { account: string; app: string }, keep: SignedKeep, deps: KeepDeps): Promise<SignedSpaceAnswer> => {
    try {
        const [chain, store] = await Promise.all([deps.chain(), deps.store()]);
        if (!(await store.mayRead(chain, whose.account, whose.app))) return { ok: false, code: "no-leave", message: NO_LEAVE };
        await deps.fold().catch(() => undefined);
        const kept = await deps.kept().catch(() => undefined);
        const ceiling = kept === true ? 0 : TAB_CEILING;
        if (overCeiling(keep.quota, ceiling)) return { ok: false, code: "refused", message: KEEP_OVER };
        const was = (await store.space(chain, whose.account)).keep ?? defaultKeep(kept === true);
        if (lowers(was, keep)) {
            let shown: SignedRemoves | undefined;
            for (;;) {
                const at = deps.now();
                const removes = await store.settle(chain, whose.account, keep, at, true);
                if (shown && !removesMore(removes, shown)) {
                    await store.setKeep(chain, whose.account, keep);
                    await store.settle(chain, whose.account, keep, at);
                    break;
                }
                const end = await deps.ask(was, keep, removes);
                if (end !== "yes") return { ok: false, code: "refused", message: KEEP_REFUSED[end] };
                shown = removes;
            }
        } else await store.setKeep(chain, whose.account, keep);
        return { ok: true, space: spaceWire(await store.space(chain, whose.account), kept) };
    } catch (e) {
        return { ok: false, code: "unavailable", message: `the settings could not be changed: ${String((e as Error)?.message ?? e).slice(0, 160)}` };
    }
};

/** The page a question is put for: its channel's key in this frame, and how Home is told on that channel. */
export type KeepPage = { key: string; send(payload: DockSignedKeep | DockSignedKeepOver): void };
type Question = { ask: number; page: KeepPage; account: string; app: string; answer(end: KeepEnd): void; off(): void };

/** The questions "this lowers a limit of your records" that are up in one frame. `ask` counts them from 1. */
export const keepAsks = (deps: AskDeps) => {
    let last = 0;
    const up = new Map<string, Question>();
    /** When the person last said no, by account and app. */
    const refused = new Map<string, number>();
    const idOf = (account: string, app: string) => `${account} ${app}`;
    const end = (q: Question, how: KeepEnd, tell: boolean) => {
        up.delete(idOf(q.account, q.app));
        q.off();
        if (how === "no") refused.set(idOf(q.account, q.app), deps.now());
        if (tell) {
            try {
                q.page.send({ kind: "dock-signed-keep-over", session: deps.session, ask: q.ask });
            } catch {
                /* Home's window is gone: nobody to tell */
            }
        }
        q.answer(how);
    };
    return {
        /** Puts a lowering to the person on `page`'s channel and resolves when it ends; or resolves at once where none is put. `waits` is called once the request is waiting on a question. */
        ask: (page: KeepPage, account: string, app: string, was: SignedKeep, asked: SignedKeep, removes: SignedRemoves, waits?: () => void): Promise<KeepEnd> =>
            new Promise<KeepEnd>((resolve) => {
                const id = idOf(account, app);
                if (up.has(id)) return resolve("busy");
                const no = refused.get(id);
                if (no !== undefined && deps.now() - no < KEEP_AGAIN_MS) return resolve("quiet");
                const made: Question = { ask: ++last, page, account, app, answer: resolve, off: () => undefined };
                try {
                    page.send({ kind: "dock-signed-keep", session: deps.session, ask: made.ask, app, account, was, asked, removes });
                } catch {
                    return resolve("over");
                }
                made.off = deps.later(() => end(made, "over", true), KEEP_UP_MS);
                up.set(id, made);
                waits?.();
            }),
        /** Home's answer, on the channel `key`, to the question numbered `ask`, for who is signed in there (`account`). False: no such question is up. */
        answer: (key: string, ask: number, account: string, yes: boolean): boolean => {
            const q = [...up.values()].find((one) => one.page.key === key && one.ask === ask && one.account === account);
            if (!q) return false;
            end(q, yes ? "yes" : "no", false);
            return true;
        },
        /** The channel `key` closed: a question put on it is over, and Home, which closed it, is not told. */
        closed: (key: string): void => {
            for (const q of [...up.values()]) if (q.page.key === key) end(q, "over", false);
        },
        /** The questions that are up: for a test. */
        up: (): { ask: number; key: string; account: string; app: string }[] => [...up.values()].map((q) => ({ ask: q.ask, key: q.page.key, account: q.account, app: q.app })),
    };
};
