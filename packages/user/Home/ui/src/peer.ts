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
// AN APP THAT IS NOT OPEN. With the account's setting "may reach me when closed" for the app,
// the dock is present for the app without its page:
// a blob for it is HELD here, briefly (`HOLD_MS`, `HOLD_MAX` an app), the dock says so in its own bar (who, and
// which app: nothing of the blob) and loads the app's page in the background; the page gets what was held when
// it says `present`. Without the setting a blob for an app with no page is dropped.
//
// WHAT A BLOB IS. A message envelope of the app's published message schema (./peer-schema.ts): the dock reads its
// header, on the way out and on the way in, and passes only what the app's own schema names, sealed where the
// schema says sealed. It never reads a body. A blob that fails: the sending page gets a typed error
// (`bad-envelope`, `unknown-type`, `no-schema`); an arriving one is dropped and nobody is told.
//
// CALLS (./peer-calls.ts) are the optional pairing over that: an envelope with a call's id is a request or a
// reply to one, and a reply passes only for the request that waits for it (`unsolicited-reply`). The dock never
// picks among replies.
//
// THE FULL ADDRESS OF AN END IS (account, app, instance). An instance is one connection to the introducer (this
// dock's, in this browser profile; the same account's dock elsewhere is another), named by an id the NODE makes
// when the socket opens. A page never says its own instance, as it never says its app: the node says which
// instance a blob is from, and the dock hands that to the page with it. A page may name the instance a blob is
// FOR (one it was told a blob came from); none: every instance of that account. A label, not a key.
//
// Nothing here touches the document, the network or a clock of its own: tested without a browser.
import { accountNamePattern, appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import type { PageId } from "./carry";
import type { Watch } from "./hooks";
import type { Delivery, Link } from "./intro-link";
import { KIND, MAX_BLOB, MAX_LABELS, isInstance } from "./intro-wire";
import { peerCalls } from "./peer-calls";
import type { SchemaCheck } from "./peer-schema";

/** An account's name. */
const ACCOUNT = accountNamePattern;
export const isAccount = (name: unknown): name is string => typeof name === "string" && ACCOUNT.test(name);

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
/** (A contact's being one, and where an account is reached, have no clock: each is watched, and its watch says when it changes.) */
/** For how many accounts a contact's being one, and where an account is reached, are each kept at once (a watch held open for each): past it, the one unused longest goes. */
export const WATCHED_ACCOUNTS = 32;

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
    held(): Held[];
    /** What was held for `app` is let go (the person said so in the dock's bar). */
    dismiss(app: string): void;
    /** The apps that have said `present` since the dock started as this account: the settings list them. */
    seen(): string[];
    contact(account: string): Promise<boolean>;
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
    /** Whether `account` is one of this account's contacts: watched (it says when the contacts changed). */
    isContact(account: string): Watch<boolean>;
    blocked?(account: string): boolean;
    receive?(app: string, account: string, contact: boolean): boolean;
    present?(app: string, account: string, contact: boolean): boolean;
    notify?(app: string, account: string, contact: boolean): boolean;
    contactChanged?(account: string): void;
    /** The origin of the node `account`'s profile names, watched; null: none, or this node. */
    providerOf(account: string): Watch<string | null>;
    /** A connection of this account's to a provider's introducer (undefined: this node's). `opened`: the node gave it this instance id. */
    link(provider: string | undefined, delivery: (delivery: Delivery) => void, opened: (instance: string) => void): Link;
    /** The check of a blob's envelope against the schema its app publishes (./peer-schema.ts). */
    schema: SchemaCheck;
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
    const holding = new Map<string, { from: string; instance: string; data: Uint8Array; stop(): void }[]>();
    /** This dock's instance id at its own node, once the node said it. */
    let instance: string | undefined;
    const spoke = new Map<string, number>();
    const asking = new Map<string, (here: boolean) => void>();
    const answered = new Map<string, number[]>();
    let requests: { from: string; at: number }[] = [];
    /**
     * WHAT IS WATCHED OF AN ACCOUNT, kept while it is used: `of(account)` is its answer now (the first to come is waited
     * for; `none` where it could not be read), and what the watch hands after that takes its place as it comes. WHAT
     * WAS HANDED HOLDS NO LONGER (an item with neither answer nor failure): nothing is kept of it, and whoever asks
     * next asks anew. `ms`, for a value whose watch does not say when it changes: whoever asks that long or longer
     * after it was asked for asks anew, and a failure is remembered as `none` for as long. WITH NO `ms` NOTHING IS
     * ASKED ANEW BY A CLOCK, and a failure is not kept: `none` for whoever waits, and whoever asks next asks anew.
     */
    const watched = <T>(open: (account: string) => Watch<T>, none: T, changed?: (account: string) => void) => {
        type Kept = { now: Promise<T>; last?: T; stop(): void };
        const kept = new Map<string, Kept>();
        const drop = (account: string, one: Kept) => {
            if (kept.get(account) === one) kept.delete(account);
            one.stop();
        };
        return {
            last(account: string) {
                return kept.get(account)?.last ?? none;
            },
            of(account: string): Promise<T> {
                const had = kept.get(account);
                if (had) {
                    // (Used now: the last to go where there are too many.)
                    kept.delete(account);
                    kept.set(account, had);
                    return had.now;
                }
                let first: ((said: T) => void) | undefined;
                let over = false;
                /** Whether the call that opened the watch has returned: only then is there a stop to call. */
                let opened = false;
                const one: Kept = {
                    now: new Promise<T>((said) => (first = said)),
                    stop: () => {
                        over = true;
                        if (opened) stop();
                        // (Whoever still waits for its first answer is not left waiting.)
                        first?.(none);
                        first = undefined;
                    },
                };
                kept.set(account, one);
                const oldest = kept.size > WATCHED_ACCOUNTS ? kept.entries().next().value : undefined;
                if (oldest) drop(oldest[0], oldest[1]);
                const stop = open(account)((item) => {
                    // (What was handed holds no longer. Still waited for: the answer that follows is the first.)
                    if (item.error || item.data === undefined) {
                        if (first && !item.error) return;
                        drop(account, one);
                        if (one.last !== undefined && one.last !== none) changed?.(account);
                        return;
                    }
                    const said = item.data;
                    const previous = one.last;
                    one.last = said;
                    if (first) {
                        first(said);
                        first = undefined;
                    } else {
                        one.now = Promise.resolve(said);
                        if (previous !== said) changed?.(account);
                    }
                });
                opened = true;
                if (over) stop();
                return one.now;
            },
            clear() {
                for (const one of [...kept.values()]) one.stop();
                kept.clear();
            },
        };
    };
    const contacts = watched(deps.isContact, false, deps.contactChanged);
    const providers = watched(deps.providerOf, null);
    /** Each account's things are its own: what was begun for the last one is dropped when it comes back. */
    let era = 0;
    const calls = peerCalls({ later: deps.later });

    const pagesOf = (app: string) => [...presented].filter(([, of]) => of === app).map(([page]) => page);
    const reachable = (app: string) => deps.serves(app) && (pagesOf(app).length > 0 || deps.reachClosed().includes(app));
    const own = () => links.get("");
    const linkTo = (provider: string | undefined) => {
        const key = provider ?? "";
        let had = links.get(key);
        if (!had)
            links.set(
                key,
                (had = {
                    link: deps.link(provider, arrived, (id) => {
                        // (This node's word for this dock's connection: said to the pages that are present.)
                        if (provider !== undefined || links.get(key) !== had) return;
                        instance = id;
                        for (const page of presented.keys()) deps.tell(page, { dock: 1, type: "peer-instance", instance: id });
                    }),
                    apps: new Set(),
                }),
            );
        return had;
    };
    const mayReceive = (app: string, from: string) => from === deps.who() ||
        (!deps.blocked?.(from) && (deps.receive?.(app, from, contacts.last(from)) ?? true));
    const sync = () => {
        if (!deps.who()) return;
        for (const [app, held] of holding) {
            const retained = held.filter((item) => {
                if (reachable(app) && mayReceive(app, item.from)) return true;
                item.stop();
                return false;
            });
            if (retained.length) holding.set(app, retained);
            else holding.delete(app);
            if (retained.length !== held.length) deps.changed();
        }
        const labels = [...new Set([...presented.values(), ...deps.reachClosed()])].filter((app) => deps.serves(app)).sort().slice(0, MAX_LABELS);
        // (Nothing to be present for and no connection yet: none is made.)
        if (labels.length === 0 && !own()) return;
        const mine = linkTo(undefined);
        mine.apps = new Set(labels);
        mine.link.labels(labels);
    };
    const contact = async (account: string): Promise<boolean> => {
        await contacts.of(account);
        return contacts.last(account);
    };
    const provider = (account: string): Promise<string | undefined> => providers.of(account).then((named) => named ?? undefined);

    const hand = (app: string, from: string, sender: string, data: Uint8Array, to: PageId[]) => {
        for (const page of to) deps.tell(page, { dock: 1, type: "peer-message", from, instance: sender, data });
    };
    /** Requests this dock's pages made with `call`: where each reply goes. */
    const calling = new Map<string, (from: string, sender: string, data: Uint8Array) => void>();
    /** The same, by the page and the number it gave its `call` message: what `call-close` names. */
    const opened = new Map<string, { to: string; id: bigint }>();
    const hold = (app: string, from: string, sender: string, data: Uint8Array) => {
        let of = holding.get(app);
        if (!of) holding.set(app, (of = []));
        if (of.length >= HOLD_MAX) return;
        const kept = {
            from,
            instance: sender,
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
        const { from, app, kind, data, instance: sender } = delivery;
        if (!me || !isAccount(from) || !appNamePattern.test(app) || deps.blocked?.(from)) return;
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
                if (then !== era || !reachable(app) || deps.blocked?.(from) || !(deps.present?.(app, from, is) ?? is)) return;
                own()?.link.send(from, app, KIND.here, data).catch(() => undefined);
            });
            return;
        }
        if (kind !== KIND.blob || data.length > MAX_BLOB || !reachable(app)) return;
        const answer = (spoke.get(`${from}|${app}`) ?? -Infinity) > deps.now() - ANSWER_MS;
        // THE ENVELOPE FIRST: what the app's schema does not name is dropped before it counts as anybody's request.
        void deps.schema.check(app, data).then(async (verdict) => {
            if (then !== era || !verdict.ok) return;
            if (deps.receive && from !== me) await contact(from);
            if (then !== era || !mayReceive(app, from)) return;
            const call = verdict.call;
            if (call?.half === "reply") {
                // A reply passes only for a request that waits for it from there. EVERY one that fits is handed
                // on, with who sent it: the dock does not pick.
                if (!calls.replied(app, from, sender, call.id, verdict.header?.type ?? "")) return;
                const to = calling.get(`${app}|${from}|${call.id}`);
                if (to) return to(from, sender, data);
            }
            const known = answer || from === me || (await contact(from));
            if (then !== era || !mayReceive(app, from) || !(known || request(from))) return;
            if (call?.half === "request" && !calls.owed(app, from, sender, call.id, call.reply)) return;
            const to = pagesOf(app);
            if (to.length) hand(app, from, sender, data, to);
            else if (deps.serves(app) && deps.reachClosed().includes(app)) hold(app, from, sender, data);
        }, () => undefined);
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
        calls.reset();
        calling.clear();
        opened.clear();
        instance = undefined;
        deps.schema.reset();
        contacts.clear();
        providers.clear();
        if (had) deps.changed();
    };

    return {
        sync,
        reset,
        seen: () => [...seen].sort(),
        contact,
        cost: () => own()?.link.cost,
        held: () => [...holding].flatMap(([app, of]) => [...new Set(of.map((h) => h.from))]
            .filter((from) => mayReceive(app, from) && (deps.notify?.(app, from, contacts.last(from)) ?? true))
            .map((from) => ({ app, from, count: of.filter((h) => h.from === from).length }))),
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
            if (!deps.serves(app) || !appNamePattern.test(app)) return true;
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
                // (The instance id, if the node has said it: said again, as `peer-instance`, whenever it changes.)
                reply({ ok: true, value: instance });
                // What was held for the app while it had no page: this page's now, in the order it came.
                const of = holding.get(app);
                if (of) {
                    holding.delete(app);
                    for (const kept of of) {
                        kept.stop();
                        if (mayReceive(app, kept.from)) hand(app, kept.from, kept.instance, kept.data, [page]);
                    }
                    deps.changed();
                }
                return true;
            }
            if (m.op !== "send" && m.op !== "call" && m.op !== "call-close" && m.op !== "is-present") return true;
            if (!isAccount(m.account)) return no("bad-arguments", "not an account's name"), true;
            const to = m.account;
            // (The instance a blob is FOR. Never the page's own: that is the node's word.)
            const only = (m as { instance?: unknown }).instance;
            if (only !== undefined && !isInstance(only)) return no("bad-arguments", "not an instance's id"), true;
            if (m.op === "call-close") {
                // (`call`: the number the page gave its `call` message. The call is then answered, with how many came.)
                const open = opened.get(`${page}|${String((m as { call?: unknown }).call)}`);
                if (open) calls.close(app, open.to, open.id);
                return reply({ ok: true }), true;
            }
            if (deps.blocked?.(to)) {
                if (m.op === "is-present") reply({ ok: true, value: false });
                else no("unavailable", "not sent");
                return true;
            }
            if (presented.get(page) !== app) return no("unavailable", "this page has not said it is present"), true;
            const then = era;
            const through = async () => {
                const at = await provider(to);
                if (then !== era || deps.blocked?.(to)) throw new Error("the account changed");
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
            if (m.op === "send" || m.op === "call") {
                if (!(m.data instanceof Uint8Array)) return no("bad-arguments", "not bytes"), true;
                if (m.data.length > MAX_BLOB) return no("too-large", `more than ${MAX_BLOB} bytes are not passed on`), true;
                const bytes = m.data;
                // `call`: the replies come to this page as `peer-call-reply` with this message's id, each with who
                // sent it, and the message is answered (with how many came) when the call is over.
                const waits = m.op === "call";
                void deps.schema.check(app, bytes).then(
                    (verdict) => {
                        if (then !== era) return no("unavailable", "the account changed");
                        if (!verdict.ok) return no(verdict.code, verdict.message);
                        const call = verdict.call;
                        const asks = call?.half === "request" ? call : undefined;
                        if (waits && !asks) return no("bad-arguments", "not the request of a call of this app's message schema");
                        // A reply goes to the ONE instance that asked, and only while its request waits.
                        if (call?.half === "reply" && !(only !== undefined && calls.answering(app, to, only, call.id, verdict.header?.type ?? "")))
                            return no("unsolicited-reply", only === undefined ? "a reply is for the instance that asked: name it" : `no request of that instance of ${to} waits for that reply`);
                        const at = asks && `${app}|${to}|${asks.id}`;
                        let heard = 0;
                        let refused = false;
                        const over = () => {
                            if (!at || !waits) return;
                            calling.delete(at);
                            opened.delete(`${page}|${m.id}`);
                            if (!refused) reply({ ok: true, value: heard });
                        };
                        if (asks && !calls.asked(app, to, asks.id, asks.reply, only, over)) return no("rate", "a call with that id waits already, or too many calls wait");
                        if (asks && waits) opened.set(`${page}|${m.id}`, { to, id: asks.id });
                        if (at && waits)
                            calling.set(at, (from, sender, data) => {
                                heard++;
                                deps.tell(page, { dock: 1, type: "peer-call-reply", id: m.id, from, instance: sender, data });
                            });
                        /** Not sent after all: the call is over, and the page is told why. */
                        const failed = (code: string, message: string) => {
                            refused = true;
                            if (asks) calls.close(app, to, asks.id);
                            no(code, message);
                        };
                        spoke.set(`${to}|${app}`, deps.now());
                        void through().then(
                            ({ of, at }) =>
                                then !== era || deps.blocked?.(to) ? failed("unavailable", "not sent") : of.link.send(to, app, KIND.blob, bytes, only).then(
                                    (status) => {
                                        if (status === "accepted") {
                                            if (!waits) reply({ ok: true });
                                        } else if (status === "no-instance") failed("no-instance", `${to} has no such instance here now`);
                                        else if (status === "too-large") failed("too-large", "the node takes no blob that large");
                                        else if (status === "rate") failed("rate", "too many, too fast: try again in a moment");
                                        else failed("unavailable", "the node did not take it");
                                    },
                                    (why: Error) => (unreachable(at) ? failed("unreachable", "that account's provider is another node, which this dock cannot reach yet") : failed("unavailable", why.message)),
                                ),
                            () => failed("unavailable", "not sent"),
                        );
                    },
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
                    then !== era || deps.blocked?.(to) ? done(false) : of.link.send(to, app, KIND.ask, nonce).then(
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
