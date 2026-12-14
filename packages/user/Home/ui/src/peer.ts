// THE DOCK AS THE ROUTER AND THE WITNESS OF THE APP, for the peer introducer.
//
// Two accounts that are both online pass each other a small sealed blob, for ONE app, with no transaction: each
// account's dock holds the account's one connection to its provider's introducer (the node-local service
// `x-intro`: intro-link.ts), and an app's page reaches it only through the dock (common-lib dock.ts `dock.peer`).
//
// WHICH APP IS THE DOCK'S WORD. A page says `{ dock: 1, type: "peer", op, … }` and names no app; the dock knows
// the app by THE FRAME IT MADE for it (main.ts: the window the message came from, at that app's origin), and
// states that label to the node on a connection that is the account's. So:
//   - a page of app X cannot send as app Y: nothing it says is read as an app's name;
//   - a blob for app Y is handed to Y's pages only, and only to those that said `present`;
//   - the node, for its part, passes what (A, X) sent to (B, X) and to no other label of B.
//
// WHO MAY REACH THE ACCOUNT. The account's contacts are on its device (the Contacts app's plugin), which the node
// cannot see: so the gate is HERE, in the dock of the account that is asked.
//   - "Are you there for this app?" is answered (yes) only to an account that is one of this account's contacts,
//     and only for an app that is reachable now. To anybody else nothing is said, as when nobody is here.
//   - A blob from a contact, from the account's own other devices, or in answer to something this account's app
//     sent to that account in the last minutes: handed on.
//   - A blob from anybody else is a REQUEST: `REQUESTS_PER_SENDER` are let through an hour for each sender (and
//     `REQUESTS_ALL` an hour in all), the rest dropped. The sender is told nothing either way.
//
// AN APP THAT IS NOT OPEN. With the account's setting "may reach me when closed" for the app (main.ts: on for
// `chat`, off for the rest until the account says otherwise) the dock is present for the app without its page:
// a blob for it is HELD here, briefly (`HOLD_MS`, `HOLD_MAX` an app), the dock says so in its own bar (who, and
// which app: nothing of the blob) and loads the app's page in the background; the page gets what was held when
// it says `present`. Without the setting a blob for an app with no page is dropped.
//
// Nothing here touches the document, the network or a clock of its own: tested without a browser.
import type { PageId } from "./carry";
import type { Delivery, Link } from "./intro-link";
import { KIND, MAX_BLOB, MAX_LABELS } from "./intro-wire";

/** An account's name. */
const ACCOUNT = /^[a-z][a-z0-9-]{0,9}$/;
export const isAccount = (name: unknown): name is string => typeof name === "string" && ACCOUNT.test(name) && !name.endsWith("-");

/** How long a blob for an app that is not open is held. */
export const HOLD_MS = 60_000;
/** The most blobs held for one app. */
export const HOLD_MAX = 8;
/** Blobs let through from one sender who is not a contact, an hour; and from all such senders. */
export const REQUESTS_PER_SENDER = 3;
export const REQUESTS_ALL = 20;
export const REQUEST_WINDOW_MS = 3_600_000;
/** How long after this account's app sent to an account that account's blobs for the app are answers. */
export const ANSWER_MS = 120_000;
/** How long "are you there?" waits for a yes. */
export const ASK_MS = 3000;
/** "Are you there?" answered to one contact, a minute. */
export const ASKS_PER_MINUTE = 12;
/** How long a contact's being one, and an account's provider, are remembered. */
export const CONTACT_MS = 30_000;
export const PROVIDER_MS = 300_000;

/** What is held for an app that is not open, as the dock's bar says it: who, which app, how many. Nothing of the blobs. */
export type Held = { app: string; from: string; count: number };

export interface PeerRouter {
    /** A message from the page `page`, a frame the dock made for `app`. `true`: it was one of the introducer's. */
    from(page: PageId, app: string, data: unknown): boolean;
    /** The page is gone. */
    gone(page: PageId): void;
    /** What the dock is present for is worked out again (a setting changed, the account's apps were read). */
    sync(): void;
    /** The account changed, or nobody is signed in: every connection is closed and nothing is kept. */
    reset(): void;
    /** The account's contacts changed: asked again. */
    contactsChanged(): void;
    held(): Held[];
    /** What was held for `app` is let go (the person said so in the dock's bar). */
    dismiss(app: string): void;
    /** The apps that have said `present` since the dock started as this account: the settings list them. */
    seen(): string[];
    /** What the account's own connection has cost: for a walk that measures. */
    cost(): Link["cost"] | undefined;
}

type Reply = { ok: true; value?: unknown } | { ok: false; code: string; message: string };
const hexOf = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

export const peerRouter = (deps: {
    who(): string | null;
    /** To a page's window, at its app's origin. */
    tell(page: PageId, message: object): void;
    /** Whether `app` is one of the dock's apps for this account. */
    serves(app: string): boolean;
    /** The apps the account lets be reached while their page is closed (those the dock serves). */
    reachClosed(): string[];
    /** Whether `account` is one of this account's contacts. */
    isContact(account: string): Promise<boolean>;
    /** The origin of the node `account`'s profile names; undefined: none, or this node. */
    providerOf(account: string): Promise<string | undefined>;
    /** A connection of this account's to a provider's introducer (undefined: this node's). */
    link(provider: string | undefined, delivery: (delivery: Delivery) => void): Link;
    /** The app's page is loaded in the background, where it is not open. */
    wake(app: string): void;
    /** What `held()` says changed. */
    changed(): void;
    now(): number;
    later(run: () => void, ms: number): () => void;
    /** `n` bytes nobody can guess. */
    random(n: number): Uint8Array;
}): PeerRouter => {
    const presented = new Map<PageId, string>();
    const seen = new Set<string>();
    const links = new Map<string, { link: Link; apps: Set<string> }>();
    const holding = new Map<string, { from: string; data: Uint8Array; stop(): void }[]>();
    const spoke = new Map<string, number>();
    const asking = new Map<string, (here: boolean) => void>();
    const answered = new Map<string, number[]>();
    let requests: { from: string; at: number }[] = [];
    const contacts = new Map<string, { is: Promise<boolean>; at: number }>();
    const providers = new Map<string, { of: Promise<string | undefined>; at: number }>();
    /** Each account's things are its own: what was begun for the last one is dropped when it comes back. */
    let era = 0;

    const pagesOf = (app: string) => [...presented].filter(([, of]) => of === app).map(([page]) => page);
    const reachable = (app: string) => deps.serves(app) && (pagesOf(app).length > 0 || deps.reachClosed().includes(app));
    const own = () => links.get("");
    const linkTo = (provider: string | undefined) => {
        const key = provider ?? "";
        let had = links.get(key);
        if (!had) links.set(key, (had = { link: deps.link(provider, arrived), apps: new Set() }));
        return had;
    };
    const sync = () => {
        if (!deps.who()) return;
        const labels = [...new Set([...presented.values(), ...deps.reachClosed()])].filter((app) => deps.serves(app)).sort().slice(0, MAX_LABELS);
        // (Nothing to be present for and no connection yet: none is made.)
        if (labels.length === 0 && !own()) return;
        const mine = linkTo(undefined);
        mine.apps = new Set(labels);
        mine.link.labels(labels);
    };
    const contact = (account: string): Promise<boolean> => {
        const had = contacts.get(account);
        if (had && deps.now() - had.at < CONTACT_MS) return had.is;
        const is = deps.isContact(account).catch(() => false);
        contacts.set(account, { is, at: deps.now() });
        return is;
    };
    const provider = (account: string): Promise<string | undefined> => {
        const had = providers.get(account);
        if (had && deps.now() - had.at < PROVIDER_MS) return had.of;
        const of = deps.providerOf(account).catch(() => undefined);
        providers.set(account, { of, at: deps.now() });
        return of;
    };

    const hand = (app: string, from: string, data: Uint8Array, to: PageId[]) => {
        for (const page of to) deps.tell(page, { dock: 1, type: "peer-message", from, data });
    };
    const hold = (app: string, from: string, data: Uint8Array) => {
        let of = holding.get(app);
        if (!of) holding.set(app, (of = []));
        if (of.length >= HOLD_MAX) return;
        const kept = {
            from,
            data,
            stop: deps.later(() => {
                const now = holding.get(app);
                if (!now) return;
                const left = now.filter((h) => h !== kept);
                if (left.length) holding.set(app, left);
                else holding.delete(app);
                deps.changed();
            }, HOLD_MS),
        };
        of.push(kept);
        deps.changed();
        deps.wake(app);
    };
    /** Whether a blob from `from`, who is not a contact, is let through as a request. Counted when it is. */
    const request = (from: string): boolean => {
        const since = deps.now() - REQUEST_WINDOW_MS;
        requests = requests.filter((r) => r.at > since);
        if (requests.length >= REQUESTS_ALL || requests.filter((r) => r.from === from).length >= REQUESTS_PER_SENDER) return false;
        requests.push({ from, at: deps.now() });
        return true;
    };
    const arrived = (delivery: Delivery) => {
        const me = deps.who();
        const { from, app, kind, data } = delivery;
        if (!me || !isAccount(from) || !isAccount(app)) return;
        const then = era;
        if (kind === KIND.here) {
            // The answer to a question this dock asked: by the account it was asked of, with the question's own number.
            const key = `${from}|${app}|${hexOf(data)}`;
            asking.get(key)?.(true);
            return;
        }
        if (kind === KIND.ask) {
            if (data.length !== 8 || !reachable(app)) return;
            const since = deps.now() - 60_000;
            const times = (answered.get(from) ?? []).filter((at) => at > since);
            if (times.length >= ASKS_PER_MINUTE) return;
            answered.set(from, [...times, deps.now()]);
            void contact(from).then((is) => {
                if (!is || then !== era || !reachable(app)) return;
                own()?.link.send(from, app, KIND.here, data).catch(() => undefined);
            });
            return;
        }
        if (kind !== KIND.blob || data.length > MAX_BLOB || !reachable(app)) return;
        const answer = (spoke.get(`${from}|${app}`) ?? -Infinity) > deps.now() - ANSWER_MS;
        void (answer || from === me ? Promise.resolve(true) : contact(from)).then((known) => {
            if (then !== era || !(known || request(from))) return;
            const to = pagesOf(app);
            if (to.length) hand(app, from, data, to);
            else if (deps.serves(app) && deps.reachClosed().includes(app)) hold(app, from, data);
        });
    };

    const reset = () => {
        era++;
        for (const { link } of links.values()) link.close();
        links.clear();
        presented.clear();
        seen.clear();
        for (const of of holding.values()) for (const kept of of) kept.stop();
        const had = holding.size > 0;
        holding.clear();
        spoke.clear();
        for (const done of [...asking.values()]) done(false);
        asking.clear();
        answered.clear();
        requests = [];
        contacts.clear();
        providers.clear();
        if (had) deps.changed();
    };

    return {
        sync,
        reset,
        contactsChanged: () => contacts.clear(),
        seen: () => [...seen].sort(),
        cost: () => own()?.link.cost,
        held: () => [...holding].flatMap(([app, of]) => [...new Set(of.map((h) => h.from))].map((from) => ({ app, from, count: of.filter((h) => h.from === from).length }))),
        dismiss(app) {
            const of = holding.get(app);
            if (!of) return;
            for (const kept of of) kept.stop();
            holding.delete(app);
            deps.changed();
        },
        gone(page) {
            if (presented.delete(page)) sync();
        },
        from(page, app, data) {
            const m = data as { dock?: unknown; type?: unknown; op?: unknown; id?: unknown; account?: unknown; data?: unknown } | null;
            if (!m || m.dock !== 1 || m.type !== "peer") return false;
            // (THE APP IS `app`: the frame this came from. Nothing in the message is read as one.)
            if (!deps.serves(app) || !isAccount(app)) return true;
            const reply = (said: Reply) => typeof m.id === "number" && deps.tell(page, { dock: 1, type: "peer-reply", id: m.id, ...said });
            const no = (code: string, message: string) => reply({ ok: false, code, message });
            const me = deps.who();
            if (m.op === "absent") {
                if (presented.delete(page)) sync();
                return true;
            }
            if (typeof m.id !== "number") return true;
            if (!me) return no("signed-out", "nobody is signed in"), true;
            if (m.op === "present") {
                presented.set(page, app);
                seen.add(app);
                sync();
                reply({ ok: true });
                // What was held for the app while it had no page: this page's now, in the order it came.
                const of = holding.get(app);
                if (of) {
                    holding.delete(app);
                    for (const kept of of) {
                        kept.stop();
                        hand(app, kept.from, kept.data, [page]);
                    }
                    deps.changed();
                }
                return true;
            }
            if (m.op !== "send" && m.op !== "is-present") return true;
            if (!isAccount(m.account)) return no("bad-arguments", "not an account's name"), true;
            const to = m.account;
            if (presented.get(page) !== app) return no("unavailable", "this page has not said it is present"), true;
            const then = era;
            const through = async () => {
                const at = await provider(to);
                if (then !== era) throw new Error("the account changed");
                const of = linkTo(at);
                if (at !== undefined && !of.apps.has(app)) {
                    of.apps.add(app);
                    of.link.labels([...of.apps].sort().slice(0, MAX_LABELS));
                }
                return { of, at };
            };
            /** Another provider's node that could not be reached is not kept trying. */
            const unreachable = (at: string | undefined) => {
                if (at === undefined) return false;
                links.get(at)?.link.close();
                links.delete(at);
                return true;
            };
            if (m.op === "send") {
                if (!(m.data instanceof Uint8Array)) return no("bad-arguments", "not bytes"), true;
                if (m.data.length > MAX_BLOB) return no("too-large", `more than ${MAX_BLOB} bytes are not passed on`), true;
                const bytes = m.data;
                spoke.set(`${to}|${app}`, deps.now());
                void through().then(
                    ({ of, at }) =>
                        of.link.send(to, app, KIND.blob, bytes).then(
                            (status) => {
                                if (status === "accepted") reply({ ok: true });
                                else if (status === "too-large") no("too-large", "the node takes no blob that large");
                                else if (status === "rate") no("rate", "too many, too fast: try again in a moment");
                                else no("unavailable", "the node did not take it");
                            },
                            (why: Error) => (unreachable(at) ? no("unreachable", "that account's provider is another node, which this dock cannot reach yet") : no("unavailable", why.message)),
                        ),
                    () => no("unavailable", "not sent"),
                );
                return true;
            }
            // "Is `to` here for this app?": asked of `to`'s own dock, which answers only its contacts.
            const nonce = deps.random(8);
            const key = `${to}|${app}|${hexOf(nonce)}`;
            let stop: () => void = () => undefined;
            const done = (here: boolean) => {
                if (!asking.delete(key)) return;
                stop();
                reply({ ok: true, value: here });
            };
            asking.set(key, done);
            stop = deps.later(() => done(false), ASK_MS);
            void through().then(
                ({ of, at }) =>
                    of.link.send(to, app, KIND.ask, nonce).then(
                        (status) => {
                            if (status === "rate" && asking.delete(key)) {
                                stop();
                                no("rate", "too many, too fast: try again in a moment");
                            }
                        },
                        () => {
                            unreachable(at);
                            done(false);
                        },
                    ),
                () => done(false),
            );
            return true;
        },
    };
};
