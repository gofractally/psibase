// THE USER'S PREFERENCES (2026-12-10; Home's README, decision 24; what a builder of an app's page needs is in
// packages/user/Supervisor/DOCK-APPS.md, "The user's preferences").
//
// What a person chose for themselves and every app is expected to honour. THE FIRST KEY IS `appearance`: "dark",
// "light", or "auto" (what the device prefers, live when the device changes). A later key (reduced motion, a
// language) is one more name in the same object: read, kept and told the same way.
//
// WHERE THEY ARE KEPT: on this device, per account, in ONE COOKIE OF THE NETWORK'S OWN DOMAIN
// (`psibase-preferences`, `Domain=<network>`), written by the dock's Settings. Why a cookie and not a store:
//   - every app's page is its own origin (`<app>.<network>`), and a cookie of the network's domain is the one thing
//     the browser gives all of them AT ONCE, before the page draws: no page is drawn in the wrong scheme first and
//     corrected after, in the dock or at its own address;
//   - no page has to load a frame of another origin, or wait for the supervisor, to know how to look.
// What that costs: any page of the network can write it (so nothing is kept here that matters to anybody's safety:
// only how things look), the node is sent it with each request, and it does not follow the account to another
// device (that takes a place on chain: see the README).
//
// WHOSE: the cookie holds each account's choices by name and says which account is in front on this device (`now`,
// which the dock sets as it signs in, switches and signs out). A page shows the preferences of the account in front.
// In the dock that account is the dock's, and the dock also SAYS them to each page (its hello, and a `preferences`
// message whenever they change), which is what a page in the dock goes by.
//
// WHAT IS DONE FOR A PAGE, so that most apps write nothing for it (`apply`):
//   - `color-scheme` on the root: the browser's own canvas, scroll bars and form controls;
//   - every rule of the page's style sheets that asks the DEVICE (`@media (prefers-color-scheme: …)`) is answered
//     with the person's choice when that is dark or light (the rule's own condition is rewritten; a sheet of another
//     origin cannot be read and is left), and is given its own words back when the choice is auto. So a page that
//     is written the ordinary way, for the device, honours the preference with no code. NO FRAME IS DRAWN WITH A
//     SHEET'S OWN WORDS FIRST: an inline sheet is answered before the task that parsed it ends, and a sheet that is
//     a file is answered in the frame it first counts in, before that frame's styles (`makeSheetWatch`);
//   - the shared UI's class (`dark` / `light` on the root) is held to the scheme;
//   - `data-scheme` on the root says the scheme, for a rule of the page's own (`:root[data-scheme="dark"] …`).
// What a page draws itself (a canvas, a terminal) it reads: `preferences.scheme`, `preferences.subscribe`.
//
// This file imports nothing: the account module and the first script of a page (`/common/preferences.js`) carry it.

/** How a person wants things to look: one scheme, or the device's. */
export type Appearance = "dark" | "auto" | "light";

/** What is drawn: the appearance, with "auto" answered by the device. */
export type Scheme = "dark" | "light";

/** The user's preferences. Every key has a default, so a page never has none. */
export interface UserPreferences {
    appearance: Appearance;
}

/** What holds for nobody in particular, and for an account that chose nothing. */
export const DEFAULT_PREFERENCES: UserPreferences = Object.freeze({ appearance: "auto" }) as UserPreferences;

/** The cookie's name. */
export const PREFERENCES_COOKIE = "psibase-preferences";

/** How many accounts' choices one device keeps (a cookie is small): the ones chosen for last. */
export const MAX_KEPT = 12;

const isAppearance = (value: unknown): value is Appearance => value === "dark" || value === "auto" || value === "light";

/** Preferences out of anything: each key that is not one of its values is the default. */
export const readPreferences = (value: unknown): UserPreferences => {
    const from = (value && typeof value === "object" ? value : {}) as Record<string, unknown>;
    return { appearance: isAppearance(from.appearance) ? from.appearance : DEFAULT_PREFERENCES.appearance };
};

/**
 * What the cookie holds. `of`: each account's choices AS THEY WERE WRITTEN (a key this library does not know, which
 * a later one wrote, is kept as it is). `now`: the account in front on this device; "": nobody.
 */
export interface Kept {
    now: string;
    of: Record<string, Record<string, unknown>>;
}

const ACCOUNT = /^[a-z0-9][a-z0-9-]{0,31}$/;

/**
 * The entry of `account` in the record `of`, IF IT IS THE RECORD'S OWN; undefined otherwise. The record is read by
 * an account's name, and an object answers some names with what is not its own (an account may be named
 * `constructor`): that is nobody's choice. EVERY READ OF THE RECORD BY A NAME GOES THROUGH HERE. (A reader, and not
 * a record with no prototype: what is kept stays a plain object, equal to one that holds the same, and a Kept that
 * was made by hand is read the same way.)
 */
const entryOf = (of: Kept["of"], account: string): Record<string, unknown> | undefined => (Object.prototype.hasOwnProperty.call(of, account) ? of[account] : undefined);

/** What is kept, out of a page's cookies (`document.cookie`). Anything that is not ours, or not well made: nothing kept. */
export const parseKept = (cookies: string): Kept => {
    const none: Kept = { now: "", of: {} };
    for (const part of cookies.split(";")) {
        const at = part.indexOf("=");
        if (at < 0 || part.slice(0, at).trim() !== PREFERENCES_COOKIE) continue;
        try {
            const said = JSON.parse(decodeURIComponent(part.slice(at + 1).trim())) as { now?: unknown; of?: unknown } | null;
            if (!said || typeof said !== "object") return none;
            const of: Kept["of"] = {};
            if (said.of && typeof said.of === "object")
                for (const [name, value] of Object.entries(said.of as Record<string, unknown>)) {
                    if (ACCOUNT.test(name) && value && typeof value === "object" && !Array.isArray(value)) of[name] = value as Record<string, unknown>;
                }
            return { now: typeof said.now === "string" && ACCOUNT.test(said.now) ? said.now : "", of };
        } catch {
            return none;
        }
    }
    return none;
};

/** The preferences of `account` in what is kept; of the account in front where none is named; the defaults for nobody. */
export const preferencesOf = (kept: Kept, account?: string | null): UserPreferences => {
    const name = account === undefined ? kept.now : (account ?? "");
    return readPreferences(name ? entryOf(kept.of, name) : undefined);
};

/** What is kept once `account` is in front and has chosen `patch` (nothing: only in front). Null: nobody is in front. */
export const withPreferences = (kept: Kept, account: string | null, patch: Partial<UserPreferences> = {}): Kept => {
    if (!account || !ACCOUNT.test(account)) return { now: "", of: kept.of };
    const chosen = Object.entries(patch).filter(([, value]) => value !== undefined);
    if (!chosen.length) return { now: account, of: kept.of };
    // (Written last, so that the accounts chosen for longest ago are the ones dropped.)
    const of: Kept["of"] = {};
    for (const [name, value] of Object.entries(kept.of)) if (name !== account) of[name] = value;
    of[account] = { ...(entryOf(kept.of, account) ?? {}), ...Object.fromEntries(chosen) };
    const names = Object.keys(of);
    for (const name of names.slice(0, Math.max(0, names.length - MAX_KEPT))) delete of[name];
    return { now: account, of };
};

/**
 * What is kept once this device has LEARNT what `account` keeps in its own files (`said`), on a device where the
 * dock never said it: the account's entry, and the account in front only where nobody was. Undefined: nothing to
 * learn (the device has the account's already, which the dock's word or the person's choice here made: it stands).
 */
export const withLearned = (kept: Kept, account: string, said: unknown): Kept | undefined => {
    // (An account that keeps nothing yet teaches nothing: the next page asks again, so a choice made elsewhere since is found.)
    if (!ACCOUNT.test(account) || entryOf(kept.of, account) || !said || typeof said !== "object" || !Object.keys(said).length) return undefined;
    const learnt = readPreferences(said);
    const front = kept.now || account;
    const next = withPreferences(kept, account, learnt);
    return { now: front, of: next.of };
};

/** Whether this device keeps nothing of `account`'s preferences (so that a page at its own address may ask for them). */
export const lacksPreferences = (account: string): boolean => {
    if (!here() || !ACCOUNT.test(account) || known().said) return false;
    try {
        return !entryOf(parseKept(document.cookie).of, account);
    } catch {
        return false;
    }
};

/** The cookie that keeps `kept`, for every host of the network `domain` (none: this host only), for a year. */
export const keptCookie = (kept: Kept, domain: string | undefined, secure: boolean): string =>
    `${PREFERENCES_COOKIE}=${encodeURIComponent(JSON.stringify(kept))}; Path=/; Max-Age=31536000; SameSite=Lax${domain ? `; Domain=${domain}` : ""}${secure ? "; Secure" : ""}`;

/** What is drawn for an appearance on a device that prefers dark, or does not. */
export const resolveScheme = (appearance: Appearance, deviceDark: boolean): Scheme => (appearance === "auto" ? (deviceDark ? "dark" : "light") : appearance);

const ASKS_DEVICE = /\(\s*prefers-color-scheme\s*:\s*(dark|light)\s*\)/gi;

/**
 * A media condition with every question of the device's scheme answered as `scheme`: `(prefers-color-scheme: X)`
 * becomes a condition that always holds where X is the scheme, and one that never does where it is not. Undefined:
 * the condition does not ask.
 */
export const mediaInScheme = (condition: string, scheme: Scheme): string | undefined => {
    ASKS_DEVICE.lastIndex = 0;
    if (!ASKS_DEVICE.test(condition)) return undefined;
    return condition.replace(ASKS_DEVICE, (_all, asked: string) => (asked.toLowerCase() === scheme ? "(min-width: 0px)" : "(max-width: 0px) and (min-width: 1px)"));
};

/** Told the preferences and the scheme they come to on this device, whenever either changes. */
export type PreferencesListener = (preferences: UserPreferences, scheme: Scheme) => void;

/**
 * What this page knows. ONE for the page, on its window: the library, the account module and the page's first
 * script each carry a copy of this file, and all of them see one answer.
 */
interface Known {
    started?: boolean;
    /** What the dock said (a page in the dock goes by this and not by the cookie). */
    said?: UserPreferences;
    current: UserPreferences;
    scheme: Scheme;
    listeners: Set<PreferencesListener>;
    /** What each rewritten rule (or `<link media>`) asked before, so that another choice starts from the page's own words. */
    asked: WeakMap<object, string>;
    device?: MediaQueryList;
    /** The sheets that are files and have not said "load" yet (`makeSheetWatch`). */
    sheets?: SheetWatch<HTMLLinkElement>;
}

const known = (): Known => {
    const held = window as Window & { __psibasePreferences?: Known };
    return (held.__psibasePreferences ??= { current: DEFAULT_PREFERENCES, scheme: "light", listeners: new Set(), asked: new WeakMap() });
};

const here = () => typeof window !== "undefined" && typeof document !== "undefined";

const answerMedia = (holder: { mediaText: string }, key: object, forced: Scheme | undefined) => {
    const asked = known().asked;
    const own = asked.get(key) ?? holder.mediaText;
    const to = forced ? mediaInScheme(own, forced) : asked.has(key) ? own : undefined;
    if (to === undefined) return;
    asked.set(key, own);
    if (holder.mediaText !== to) holder.mediaText = to;
};

/** Answers a sheet's rules. Says how it was read: not at all (another origin's), whole, or with sheets it imports (which may still be on their way). */
const answerRules = (sheet: CSSStyleSheet | CSSGroupingRule, forced: Scheme | undefined, depth = 0): "unread" | "whole" | "imports" => {
    let rules: CSSRuleList;
    let read: "whole" | "imports" = "whole";
    try {
        rules = sheet.cssRules;
    } catch {
        // A sheet of another origin: not this page's to read.
        return "unread";
    }
    for (const rule of Array.from(rules)) {
        const media = (rule as CSSMediaRule).media as MediaList | undefined;
        const imported = (rule as CSSImportRule).styleSheet as CSSStyleSheet | null | undefined;
        if (media && typeof media.mediaText === "string" && media.length) answerMedia(media, rule, forced);
        if ((rule as CSSImportRule).href !== undefined && (rule as CSSImportRule).styleSheet !== undefined) read = "imports";
        if (imported && depth < 8) answerRules(imported, forced, depth + 1);
        if ((rule as CSSGroupingRule).cssRules && depth < 8 && answerRules(rule as CSSGroupingRule, forced, depth + 1) === "imports") read = "imports";
    }
    return read;
};

/**
 * A SHEET THAT IS A FILE (`<link rel="stylesheet">`), ANSWERED BEFORE THE FIRST FRAME IT COUNTS IN.
 *
 * A browser applies such a sheet when the file has arrived (at once, as the link is added, where it still holds the
 * file in memory), and says so (the link's `load` event) in a LATER task. A frame can be drawn between the two.
 * Answering only at `load` therefore left a frame, now and then, drawn with the sheet's own words, the DEVICE's
 * scheme, on a page whose person chose the other (the dock loaded anew straight after a choice in its Settings:
 * 21 of 80 loads, measured 2026-12-12; filmed: the bar and the stage in the other palette for one frame).
 * Two moments are a page's before such a frame, and both are used:
 *   - the task in which the link was added (`startPreferences`: the observer's callback): a sheet that is in
 *     already is answered there;
 *   - for a file that arrives later, the callbacks of the frame that first uses it (`requestAnimationFrame`): they
 *     run before the frame's styles are worked out. So while a linked sheet is awaited, and the choice is the
 *     person's and not the device's (dark or light), every frame first answers the awaited sheets that have arrived.
 * Nothing runs per frame once every sheet has said `load` (or failed), nor under Auto.
 *
 * AND A SHEET THAT HAS BEEN ANSWERED IS NO LONGER AWAITED, whether or not it ever says `load` (a link that was
 * disabled and enabled again says none: it was walked at every frame for the whole patience, 20 s, on any page whose
 * theme switch does that). One that is read whole is let go in that frame. One that imports other sheets, which may
 * arrive after it, is answered for `tail` more (2 s) and then let go. So an idle page asks for no frame.
 *
 * Made with what it asks of the page, so that it is tested without a browser.
 */
export interface SheetWatch<Link extends object> {
    /** A link whose sheet is on its way. */
    await(link: Link): void;
    /** It said `load` or `error`: no longer awaited (the caller answers it once more, for good). */
    settled(link: Link): void;
    /** Looks again whether frames are to be watched (the choice changed). */
    arm(): void;
    /** How many are awaited. */
    readonly size: number;
}
export const makeSheetWatch = <Link extends object>(page: {
    /** Whether a sheet's own words are to be answered at all: false under Auto. */
    forced(): boolean;
    /** Answers the link's sheet if it has arrived. Says "whole" when it was read to its end, "imports" when it was read and imports sheets that may still be on their way; anything else: not there yet. */
    answer(link: Link): "whole" | "imports" | "unread" | undefined | void;
    /** Asks for `run` before the next frame's styles. */
    frame(run: () => void): void;
    now(): number;
    /** How long a link is awaited that says neither `load` nor `error` (one with nothing to load): then it is left to its event. */
    patience?: number;
    /** How long a sheet that was answered, and imports others, is answered on. */
    tail?: number;
}): SheetWatch<Link> => {
    const awaited = new Map<Link, number>();
    /** When a sheet with imports was first answered. */
    const answered = new Map<Link, number>();
    const patience = page.patience ?? 20000;
    const tail = page.tail ?? 2000;
    const drop = (link: Link) => {
        awaited.delete(link);
        answered.delete(link);
    };
    let asked = false;
    const turn = () => {
        asked = false;
        if (!page.forced()) return;
        const now = page.now();
        for (const [link, since] of [...awaited]) {
            const first = answered.get(link);
            if (now - since > patience || (first !== undefined && now - first > tail)) {
                drop(link);
                continue;
            }
            try {
                const read = page.answer(link);
                if (read === "whole") drop(link);
                else if (read === "imports" && first === undefined) answered.set(link, now);
            } catch {
                // Not this page's to read: left.
            }
        }
        arm();
    };
    const arm = () => {
        if (asked || !awaited.size || !page.forced()) return;
        asked = true;
        page.frame(turn);
    };
    return {
        await: (link) => {
            if (!awaited.has(link)) awaited.set(link, page.now());
            arm();
        },
        settled: drop,
        arm,
        get size() {
            return awaited.size;
        },
    };
};

/** Whether the choice is the person's and not the device's: then a sheet's question of the device is answered. */
const forcedScheme = (): Scheme | undefined => (known().current.appearance === "auto" ? undefined : known().scheme);

const answerLink = (link: HTMLLinkElement, forced: Scheme | undefined) => {
    const holder = { mediaText: link.media };
    answerMedia(holder, link, forced);
    if (holder.mediaText !== link.media) link.media = holder.mediaText;
};

const sheetWatch = (): SheetWatch<HTMLLinkElement> =>
    (known().sheets ??= makeSheetWatch<HTMLLinkElement>({
        forced: () => forcedScheme() !== undefined,
        answer: (link) => {
            const forced = forcedScheme();
            if (link.media) answerLink(link, forced);
            // (A sheet of another origin is never this page's to read: "unread" is waited for like one not there, to its `load`.)
            return link.sheet ? answerRules(link.sheet, forced) : undefined;
        },
        frame: (run) => void window.requestAnimationFrame(run),
        now: () => Date.now(),
    }));

/** A link that brings a sheet (it names a file, and is not an alternate nobody chose). */
const bringsSheet = (link: HTMLLinkElement) => !!link.relList?.contains("stylesheet") && !link.relList.contains("alternate") && !!link.getAttribute("href") && !link.disabled;

/** The page's look, held to the scheme. Called again whenever the page's sheets or its root's class change. */
const hold = () => {
    const { scheme, current } = known();
    const root = document.documentElement;
    if (root.dataset.scheme !== scheme) root.dataset.scheme = scheme;
    if (root.style.colorScheme !== scheme) root.style.colorScheme = scheme;
    const other = scheme === "dark" ? "light" : "dark";
    if (root.classList.contains(other)) root.classList.remove(other);
    if (!root.classList.contains(scheme)) root.classList.add(scheme);
    // (Auto: the device answers its own question, live; a rule that was rewritten is given its words back.)
    const forced = current.appearance === "auto" ? undefined : scheme;
    for (const sheet of [...Array.from(document.styleSheets), ...(document.adoptedStyleSheets ?? [])]) answerRules(sheet, forced);
    for (const link of Array.from(document.querySelectorAll<HTMLLinkElement>("link[media]"))) answerLink(link, forced);
    // (The choice may have become the person's while a sheet is on its way: its frames are watched from now.)
    known().sheets?.arm();
};

const deviceDark = () => {
    try {
        return (known().device ??= window.matchMedia("(prefers-color-scheme: dark)")).matches;
    } catch {
        return false;
    }
};

/** Reads what holds now, takes it for the page, and tells the listeners if it is not what held before. */
const take = () => {
    const state = known();
    let now: UserPreferences;
    try {
        now = state.said ?? preferencesOf(parseKept(document.cookie));
    } catch {
        // (A page that may not read its cookies: nobody's preferences.)
        now = state.said ?? DEFAULT_PREFERENCES;
    }
    const scheme = resolveScheme(now.appearance, deviceDark());
    const changed = !state.started || scheme !== state.scheme || JSON.stringify(now) !== JSON.stringify(state.current);
    state.current = now;
    state.scheme = scheme;
    // (A look never stops the page: whatever of this a browser does not have is left undone.)
    try {
        hold();
    } catch {
        // As above.
    }
    if (changed && state.started)
        for (const fn of [...state.listeners]) {
            try {
                fn(now, scheme);
            } catch (e) {
                console.error(e);
            }
        }
};

/** Starts the page's part, once: takes the preferences now, and again whenever they, the device or the page's sheets change. */
export const startPreferences = () => {
    if (!here()) return;
    const state = known();
    if (state.started) return;
    take();
    state.started = true;
    try {
        let waiting = false;
        const soon = () => {
            if (waiting) return;
            waiting = true;
            queueMicrotask(() => {
                waiting = false;
                try {
                    hold();
                } catch {
                    // As in `take`.
                }
            });
        };
        // A SHEET THAT IS A FILE is there to be read once it has arrived: answered in the first frame after that
        // (`makeSheetWatch`: before the frame's styles), and once more, for good, when the link says `load`.
        const watch = sheetWatch();
        const heard = new WeakSet<HTMLLinkElement>();
        /** A link as it is found. `fresh`: it was just added or changed, so its `load` is still to come. */
        const link = (node: HTMLLinkElement, fresh: boolean) => {
            if (!heard.has(node)) {
                heard.add(node);
                const settled = () => {
                    watch.settled(node);
                    soon();
                };
                // (Not once: a link given another address loads again.)
                node.addEventListener("load", settled);
                node.addEventListener("error", settled);
            }
            if (!bringsSheet(node)) return;
            // A FILE THE BROWSER STILL HOLDS (its memory cache) IS APPLIED AS THE LINK IS ADDED, with its `load` still
            // a task away: answered here, in the same task as the parser that added it, before any frame. (This was
            // the frame the walk caught: the sheet in at once, a frame, then `load`.)
            if (node.sheet) {
                try {
                    answerRules(node.sheet, forcedScheme());
                } catch {
                    // As in `take`.
                }
            }
            // And awaited until it says `load`: a file that arrives later is answered in the frame it first counts in.
            if (fresh || !node.sheet) watch.await(node);
        };
        new MutationObserver((changes) => {
            let sheets = false;
            for (const change of changes) {
                const target = change.target as Element;
                // (A link made a style sheet, or given another file, after it was added.)
                if (change.type === "attributes") {
                    if (target.tagName === "LINK") link(target as HTMLLinkElement, true);
                    continue;
                }
                // (A sheet written into after it was added.)
                if (target.tagName === "STYLE") sheets = true;
                for (const node of Array.from(change.addedNodes)) {
                    const name = (node as Element).tagName;
                    if (name === "STYLE") sheets = true;
                    else if (name === "LINK") link(node as HTMLLinkElement, true);
                    // (A piece of the page put in whole: the links inside it.)
                    else if ((node as Element).firstElementChild) for (const inner of Array.from((node as Element).querySelectorAll?.<HTMLLinkElement>("link") ?? [])) link(inner, true);
                }
            }
            if (sheets) soon();
        }).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ["rel", "href", "disabled"] });
        // (The root's own class only: a page changes classes below it all the time.)
        new MutationObserver(soon).observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });
        // (Links already in the page as this starts: one whose sheet is in was answered by `take` above, and may have said `load` long ago.)
        for (const node of Array.from(document.querySelectorAll<HTMLLinkElement>("link"))) link(node, false);
        document.addEventListener("DOMContentLoaded", soon, { once: true });
        window.addEventListener("load", soon, { once: true });
        // THE DEVICE CHANGED (auto follows it), or THE PERSON CHOSE in another tab or in the dock's Settings.
        state.device?.addEventListener?.("change", take);
        const again = () => {
            if (document.visibilityState === "visible") take();
        };
        document.addEventListener("visibilitychange", again);
        window.addEventListener("focus", again);
        window.addEventListener("pageshow", again);
        const jar = (window as Window & { cookieStore?: EventTarget }).cookieStore;
        jar?.addEventListener?.("change", take);
    } catch {
        // Taken once, above.
    }
};

/**
 * THE DOCK SAID the preferences of its account (dock.ts: its hello, and whenever they change). From then on this
 * page goes by the dock's word. Not for an app to call.
 */
export const dockSaidPreferences = (said: unknown) => {
    if (!here()) return;
    known().said = readPreferences(said);
    startPreferences();
    take();
};

/**
 * FOR THE DOCK (its Settings, and as its account changes): `account` is in front on this device from now, and has
 * chosen `patch` (nothing: only in front; null: nobody is, and nobody's preferences hold). Every page of the network
 * on this device takes it. Returns what now holds. An app does not call this: the preferences are the person's, and
 * the one place they choose is the dock's Settings.
 */
export const keepPreferences = (account: string | null, patch: Partial<UserPreferences> = {}): UserPreferences => {
    if (!here()) return DEFAULT_PREFERENCES;
    const kept = withPreferences(parseKept(document.cookie), account, patch);
    writeKept(kept);
    startPreferences();
    take();
    return preferencesOf(kept);
};

const writeKept = (kept: Kept) => {
    const host = window.location.hostname;
    // (The network's own domain: this host less its first name. A host that is a bare name or an address: itself.)
    const domain = host.includes(".") && !/^[0-9.]+$/.test(host) && !host.includes(":") ? host.slice(host.indexOf(".") + 1) : undefined;
    document.cookie = keptCookie(kept, domain, window.location.protocol === "https:");
};

/**
 * (For the library, client-plugin.ts: not for an app to call.) THE SUPERVISOR SAID what `account` keeps in its own
 * files, to a page at its own address on a device that had nothing of it: kept for every page of the network here,
 * and taken by this page now. Never over what the device already has of the account.
 */
export const learnPreferences = (account: string, said: unknown) => {
    if (!here()) return;
    try {
        const kept = withLearned(parseKept(document.cookie), account, said);
        if (!kept) return;
        writeKept(kept);
        startPreferences();
        take();
    } catch {
        // Not kept: the page goes on as it was.
    }
};

/** The user's preferences, for an app's page: what they are, what scheme they come to here, and when either changes. */
export const preferences = {
    /** The preferences that hold for this page now. Right from the page's first script on: there is no wait. */
    get current(): UserPreferences {
        if (!here()) return DEFAULT_PREFERENCES;
        startPreferences();
        return known().current;
    },
    /** The scheme the appearance comes to on this device: what to draw in. */
    get scheme(): Scheme {
        if (!here()) return "light";
        startPreferences();
        return known().scheme;
    },
    /** Told whenever the preferences, or the scheme they come to, change (the person chose; the device changed). Returns how to stop. */
    subscribe(fn: PreferencesListener): () => void {
        if (!here()) return () => undefined;
        startPreferences();
        const listeners = known().listeners;
        listeners.add(fn);
        return () => void listeners.delete(fn);
    },
};

// A page that carries this file has its preferences applied as the file is read: nothing to call.
startPreferences();
