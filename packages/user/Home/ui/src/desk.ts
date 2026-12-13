// The dock's own records and addresses (gofractally/psibase#2444): nothing
// here touches the page, so that it is tested without a browser.
//
// THE ADDRESS: `<dock>.<network>/@<app>/<the app's part of the address>`.
// The app's part is its path, query and fragment as the app has them on its
// own host; `/` alone is the desktop.
//
// WHAT IS KEPT, in this origin's local storage, PER ACCOUNT: which apps are
// open, in the order they were opened, where each was (its last route), and
// the account's favourite apps once it has edited them, and the welcome it
// is in the middle of. An account never sees another's.

/** An account's name, and so a label of a host name: nothing else is made into an address. */
import { type Relays, cleanRelays } from "./relays";

const ACCOUNT = /^[a-z][a-z0-9-]{0,17}$/;
export const isApp = (name: unknown): name is string => typeof name === "string" && ACCOUNT.test(name) && !name.endsWith("-");

/** The most a route may be: what a frame reports is its own words. */
export const MAX_ROUTE = 2000;
/** The most of a title that is shown. */
export const MAX_TITLE = 60;

/**
 * A route as an app may report it and as an address may carry it: its own
 * path, query and fragment. Not another host's (`//host`), nothing with a
 * scheme, no control characters.
 */
export const isRoute = (path: unknown): path is string =>
    // eslint-disable-next-line no-control-regex
    typeof path === "string" && path.length <= MAX_ROUTE && path.startsWith("/") && !path.startsWith("//") && !path.includes("\\") && !/[\u0000-\u001f]/.test(path);

export type Place = { app: string; path: string };

/** `/@app/rest?query#fragment` → the app and its part; undefined for the desktop and for anything else. */
export const parse = (pathname: string, search = "", hash = ""): Place | undefined => {
    const m = /^\/@([^/]+)(\/.*)?$/.exec(pathname);
    if (!m || !isApp(m[1])) return undefined;
    const path = `${m[2] ?? "/"}${search}${hash}`;
    return isRoute(path) ? { app: m[1], path } : undefined;
};

/** The dock's address for an app's route. */
export const address = (app: string, path = "/") => `/@${app}${isRoute(path) ? path : "/"}`;

/** `https://<app>.<network host>`: the network's host is this page's own host less its first label, port and all. */
export const originOf = (app: string, where: { protocol: string; host: string }) =>
    `${where.protocol}//${app}.${where.host.slice(where.host.indexOf(".") + 1)}`;

/** The most favourites that are kept. */
export const MAX_FAVS = 24;

export interface Desk {
    /** The apps that are open, in the order they were opened. */
    open: string[];
    /** Where each was: its last route. */
    routes: Record<string, string>;
    /**
     * The account's favourite apps, in the order it starred them, ONCE IT HAS EDITED THE LIST. Absent: it never has,
     * and every app the network has is shown (`favouritesOf`). Kept on this device only, as the rest of the desk is.
     */
    favs?: string[];
    /** The welcome this account is in the middle of, if any (`Welcome`, below). */
    welcome?: Welcome;
}

export const STORE_KEY = "home.desk.v1";
type Stored = { v: 1; desks: Record<string, Desk> };

const fresh = (): Desk => ({ open: [], routes: {} });

/** What is kept, as read: anything that is not what this file writes is left out. */
export const read = (text: string | null): Stored => {
    const stored: Stored = { v: 1, desks: {} };
    try {
        const raw = JSON.parse(text ?? "null") as { v?: unknown; desks?: unknown } | null;
        if (!raw || raw.v !== 1 || typeof raw.desks !== "object" || raw.desks === null) return stored;
        for (const [account, kept] of Object.entries(raw.desks as Record<string, Partial<Desk> | null>)) {
            if (!isApp(account) || !kept) continue;
            const desk = fresh();
            if (Array.isArray(kept.open)) desk.open = [...new Set(kept.open.filter(isApp))];
            if (kept.routes && typeof kept.routes === "object")
                for (const [app, path] of Object.entries(kept.routes)) if (isApp(app) && isRoute(path)) desk.routes[app] = path;
            if (Array.isArray(kept.favs)) desk.favs = [...new Set(kept.favs.filter(isApp))].slice(0, MAX_FAVS);
            const welcome = kept.welcome as Partial<Welcome> | undefined;
            // (An inviter is kept only with the invite it was checked by: `welcomeAsked`.)
            if (welcome && typeof welcome === "object" && (welcome.inviter === "" || (isApp(welcome.inviter) && isInviteId(welcome.invite))) && Number.isInteger(welcome.at) && welcome.at! >= 0 && welcome.at! <= WELCOME_APPS.length)
                desk.welcome = welcome.inviter ? { inviter: welcome.inviter, at: welcome.at!, invite: welcome.invite } : { inviter: "", at: welcome.at! };
            stored.desks[account] = desk;
        }
    } catch {
        // Nothing kept.
    }
    return stored;
};

/**
 * THE WELCOME OF A NEW ACCOUNT: an itinerary of the dock's own. A list of steps, each ONE APP'S OWN PAGE at a fixed
 * path (`WELCOME_PATH`), shown one after the other in the stage, and after the last the dock's own landing page.
 * Each page asks its one question as the account (Profile: a name and a picture; Contacts: the inviter as a contact;
 * Favor: good will to the inviter) and, whatever was answered, asks the dock for Home (`dock.open("home")`, what a
 * link to Home is): from the app the itinerary stands at, that is "this step is done" and the dock goes on.
 *
 * Kept with the account's desk, on this device: the first time an app is opened as an account the dock sends the
 * tab through the sign-in page and back ("Open <App> as <you>"), and the itinerary goes on where it was.
 *
 * `inviter`: who invited the account; "": nobody the dock knows of (an account the person made for themselves), and
 * then only the steps that need no inviter are shown. `at`: the step it stands at.
 */
export interface Welcome {
    inviter: string;
    at: number;
    /** The invite that made the account (its id as its link writes it), when `inviter` is named: what the claim is checked by. */
    invite?: string;
}

/** An invite's id as its link writes it (`invite.<network>/i/<id>`): a 32-bit number in base 36. */
export const isInviteId = (text: unknown): text is string => typeof text === "string" && /^[0-9a-z]{1,7}$/.test(text) && parseInt(text, 36) <= 0xffffffff;

/** The path every app of the itinerary serves its welcome page at. The dock makes the address; no app names it. */
export const WELCOME_PATH = "/welcome.html";
/** The apps of the itinerary, in its order, and whether each one's question is about the inviter. */
const WELCOME_APPS: readonly { app: string; aboutInviter: boolean }[] = [
    { app: "profiles", aboutInviter: false },
    { app: "contacts", aboutInviter: true },
    { app: "favor", aboutInviter: true },
];

/**
 * The steps for an account that `inviter` invited ("": nobody known), of the apps this network has: an app that is
 * not installed is left out, and so is a question about the inviter when there is none.
 */
export const welcomeSteps = (inviter: string, installed: readonly string[], invite?: string): Place[] => {
    const named = isApp(inviter) && isInviteId(invite);
    return WELCOME_APPS.filter((step) => installed.includes(step.app) && (!step.aboutInviter || named)).map((step) => ({
        app: step.app,
        path: named ? `${WELCOME_PATH}?inviter=${inviter}&invite=${invite}` : WELCOME_PATH,
    }));
};

/** Whether `path` is an app's welcome page: not a place the dock opens that app at again afterwards. */
export const isWelcomeRoute = (path: string | undefined): boolean => path === WELCOME_PATH || !!path?.startsWith(`${WELCOME_PATH}?`);

/**
 * HOW A WELCOME IS ASKED FOR: the dock's address. `/?welcome` alone: one that names nobody. `/?welcome=<inviter>&invite=<id>`
 * (where the invite's accept page sends the account it made): one that names who invited the account, WHICH IS A
 * CLAIM UNTIL THE INVITE'S RECORD ON THE CHAIN BEARS IT OUT (invited.ts; an address can name anybody). The itinerary
 * asked for, or undefined: the address asks for none, names what is not an account, names the account itself, or
 * names an inviter and no invite to check it by (nothing is said of an inviter on an address's word alone).
 */
export const welcomeAsked = (pathname: string, search: string, who: string): Welcome | undefined => {
    if (pathname !== "/") return undefined;
    const params = new URLSearchParams(search);
    const asked = params.get("welcome");
    if (asked === null) return undefined;
    if (asked === "") return { inviter: "", at: 0 };
    const invite = params.get("invite");
    if (!isApp(asked) || asked === who || !isInviteId(invite)) return undefined;
    return { inviter: asked, at: 0, invite };
};

/** The desk of `account`, made if there was none. */
export const deskOf = (stored: Stored, account: string): Desk => (stored.desks[account] ??= fresh());

export const opened = (desk: Desk, app: string, path?: string) => {
    if (!desk.open.includes(app)) desk.open.push(app);
    if (path !== undefined && isRoute(path)) desk.routes[app] = path;
};

export const closed = (desk: Desk, app: string) => {
    desk.open = desk.open.filter((a) => a !== app);
    delete desk.routes[app];
};

/**
 * THE APPS THAT LEFT THE ACCOUNT'S LIST (main.ts `readDock`: the store answered again, and an app that was loaded or
 * kept open is no longer one the dock may frame: the person removed it in the store, here or on another device, or
 * this device's copy of the list was stale). Each is returned once, loaded ones first, and nothing of it stays on the
 * desk: not open, no route. The caller takes its frame away: a page that is loaded would otherwise go on running as
 * the account, behind a gate that only refuses to load it again (review 3, "a removed app keeps running").
 */
export const leftTheList = (desk: Desk, loaded: Iterable<string>, mayShow: (app: string) => boolean): string[] => {
    const gone = [...new Set([...loaded, ...desk.open, ...Object.keys(desk.routes)])].filter((app) => !mayShow(app));
    for (const app of gone) closed(desk, app);
    return gone;
};

/**
 * THE FAVOURITES THE NETWORK'S PANEL SHOWS, of the apps this network has (`installed`, in the dock's order): the
 * account's own list where it has edited one, less what is no longer installed; EVERY installed app until then, so
 * that a new account finds each app once without looking for it.
 */
export const favouritesOf = (desk: Pick<Desk, "favs">, installed: readonly string[]): string[] =>
    desk.favs === undefined ? [...installed] : desk.favs.filter((app) => installed.includes(app));

/** Whether `app` is one of them. */
export const isFavourite = (desk: Pick<Desk, "favs">, app: string): boolean => desk.favs === undefined || desk.favs.includes(app);

/**
 * The star beside `app` was pressed: it leaves the list or joins its end. The first edit writes the list down as it
 * was shown (every installed app), so that taking one star away leaves the others.
 */
export const toggleFavourite = (desk: Desk, app: string, installed: readonly string[]) => {
    if (!isApp(app) || !installed.includes(app)) return;
    const list = desk.favs ?? [...installed];
    desk.favs = (list.includes(app) ? list.filter((a) => a !== app) : [...list, app]).slice(0, MAX_FAVS);
};

/**
 * FUEL AS ONE NUMBER: how full the account's fuel is, in whole percent of its capacity, rounded DOWN (a tank that is
 * not full never reads 100) and held to 0..100. Both amounts are whole numbers of the billing token's smallest unit,
 * in decimal digits, as the resource service's plugin says them (`fuel()`: `balance`, `capacity`). Undefined: the
 * figures are not such numbers, or there is no capacity to be a share of; nothing is guessed.
 */
export const fuelPercent = (balance: unknown, capacity: unknown): number | undefined => {
    if (typeof balance !== "string" || typeof capacity !== "string" || !/^\d{1,30}$/.test(balance) || !/^\d{1,30}$/.test(capacity)) return undefined;
    const [have, full] = [BigInt(balance), BigInt(capacity)];
    if (full === 0n) return undefined;
    return Number(have >= full ? 100n : (have * 100n) / full);
};

/** What an app says of itself, as the dock shows it: its words, cut short, one line. */
export const said = (title: unknown): string =>
    typeof title === "string"
        ? title
              // eslint-disable-next-line no-control-regex
              .replace(/[\u0000-\u001f\u007f]+/g, " ")
              .trim()
              .slice(0, MAX_TITLE)
        : "";

/**
 * WHY AN APP'S PAGE IS NOT SHOWING in its frame, when its document loaded and said nothing:
 *
 * - "no-referer": the app's host REFUSED the dock, because the browser does not say which page asks for a frame's
 *   document (a setting, an extension, a proxy), and the node lets only the dock ask. The sign: the browser did not
 *   say who asked for the dock's own small frame (`saidWhoAsked` false: opener.ts). The person can change that.
 * - "refused": anything else. Why is not known here: the app's own policy may not let the dock frame it, or its
 *   host refused for a reason of its own. (The browser is not blamed for what may be the app's.)
 *
 * Either way the app opens in a tab of its own. THERE IS NO "not opened as you yet" (until 2026-12-10 the third
 * answer, with a round through the sign-in page): the dock's session serves every app in it (README, decision 2).
 */
export const whyNotShown = (signs: { saidWhoAsked: boolean | undefined }): "no-referer" | "refused" => (signs.saidWhoAsked === false ? "no-referer" : "refused");

/**
 * AN APP'S OWN ICON, as its page told the dock: taken only if it is an image carried in the address itself (`data:`,
 * an SVG or a PNG) and of modest size. It is shown as an image (`<img>`), which runs nothing an SVG may hold and
 * loads nothing from anywhere. Anything else: undefined, and the app keeps its letter.
 */
export const MAX_ICON = 8192;
export const isIcon = (icon: unknown): icon is string => typeof icon === "string" && icon.length <= MAX_ICON && /^data:image\/(svg\+xml|png)[;,]/.test(icon);

/** Where the icons the apps told are kept, for every account of this browser (an app's icon is the app's, not an account's). */
export const ICONS_KEY = "home.icons.v1";
export const readIcons = (text: string | null): Record<string, string> => {
    const icons: Record<string, string> = {};
    try {
        const raw = JSON.parse(text ?? "null") as Record<string, unknown> | null;
        if (raw && typeof raw === "object") for (const [app, icon] of Object.entries(raw)) if (isApp(app) && isIcon(icon)) icons[app] = icon;
    } catch {
        // None kept.
    }
    return icons;
};

/**
 * The two layouts of the bar: narrow (a phone: the network's icon, the open app centred, the account's picture; a
 * panel is as wide as the screen) and wide (names beside the icons; a panel is a menu under its button).
 */
export const widthClass = (width: number): "narrow" | "wide" => (width <= 700 ? "narrow" : "wide");

/**
 * WHAT EACH APP IS CALLED, read from the one list every client reads (rust/psibase_client_plugin/apps.txt: an
 * account, the name a person reads and one line on each line, `<account> | <name> | <one line>`; `#` starts a
 * remark). In the list's order, which is the dock's. A line that is not of that form is left out.
 */
export type Named = { app: string; name: string; about: string };
export const appsOf = (text: string): Named[] => {
    const apps: Named[] = [];
    for (const raw of text.split("\n")) {
        const line = raw.trim();
        if (!line || line.startsWith("#")) continue;
        const [app, name, ...rest] = line.split("|").map((part) => part.trim());
        if (!app || !name || !isApp(app) || apps.some((a) => a.app === app)) continue;
        apps.push({ app, name, about: rest.join("|").trim() });
    }
    return apps;
};

/**
 * THE DOCK'S ACCOUNT, BY ITS TWO KEEPERS. The node says whose session this page's host has (a cookie: `who`). The
 * supervisor's frame says who the dock is entered as ON THIS DEVICE (`device`: "" nobody, undefined not said yet):
 * it is what an app's page in the dock acts through. THE RULE: while the dock shows an account, an app's page in it
 * either acts as that account or the dock offers the one press that makes it so; a page is never left to show a
 * "Sign in" of its own.
 *
 * - "agree" (and "unknown", until the frame has said anything): apps are shown.
 * - "nobody": the node has a session as `who` and this device's supervisor holds nothing of `who` (the session was
 *   made at another port of this network's host, or the browser cleared this site's storage and kept its cookie).
 *   No app is shown; the dock offers "Continue as <who>".
 * - "another": this device's supervisor is entered as somebody else (the account was changed in another tab, at
 *   another port). The node is asked again first; if they still differ no app is shown, and the dock offers both.
 */
export type Parted = "agree" | "unknown" | "nobody" | "another";
export const parted = (who: string | null, device: string | undefined): Parted => (!who || device === undefined ? "unknown" : device === who ? "agree" : device === "" ? "nobody" : "another");

/**
 * The dock's words for an account whose two keepers differ, and the presses it offers: each a round as that account
 * at the network's sign-in page, at the top, which comes back to the dock's address as it is. Where this device's
 * supervisor holds nobody, that page knows no account here and asks for the name and then the account's own
 * confirmation (its passkey): it takes no account's name from an address, and the dock does not pretend otherwise.
 */
export const partedNote = (who: string, device: string): { said: string; hint: string; presses: { account: string; label: string }[] } =>
    device === ""
        ? {
              said: `This browser cannot act as ${who} here yet.`,
              hint: `You are signed in as ${who} on this network, but this browser has not signed in at this address (a sign-in is kept for each address, port included). Sign in here once: type ${who}, then confirm with your passkey. You come straight back.`,
              presses: [{ account: who, label: `Sign in here as ${who}` }],
          }
        : {
              said: `This browser is signed in as ${device}, and this page as ${who}.`,
              hint: `Choose who to continue as. You come straight back here.`,
              presses: [
                  { account: who, label: `Continue as ${who}` },
                  { account: device, label: `Continue as ${device}` },
              ],
          };

/**
 * WHAT THE DOCK KEEPS AS THE ACCOUNT'S SETTINGS (common-lib `settings.ts`: a sealed file of the user's own, with a
 * copy on the device): how things look, and the favourite apps. `favourites` absent: the account never edited the
 * list (`favouritesOf`).
 */
export interface HomeSettings {
    appearance: "dark" | "auto" | "light";
    favourites?: string[];
    /**
     * "MAY REACH ME WHEN CLOSED", app by app, where the account said so: whether another account's page of that app
     * may reach this account through the introducer while the app's own page is not open here (peer.ts). An app
     * that is not named has the default (`REACH_DEFAULT`).
     */
    reach?: Record<string, boolean>;
    /**
     * "MAY RING YOU", app by app, where the account said so: whether the dock rings (its own bar and sound) when
     * that app's page, not shown, asks it to (ring.ts). No app may until the account says so. Ringing needs the app
     * to be reached while closed: turning this on turns that on, and turning that off turns this off (`withRing`,
     * `withReach`).
     */
    ring?: Record<string, boolean>;
    /**
     * "MAY USE THE CAMERA AND MICROPHONE", app by app, where the account said so: whether the dock lets that app's
     * frame ask the browser for them (the frame's `allow`). The browser still asks the person, for the dock's own
     * site. An app that is not named has the default (`MEDIA_DEFAULT`).
     */
    media?: Record<string, boolean>;
    /**
     * THE PERSON'S OWN STUN AND TURN SERVERS, the order between them and the host's, and "relay only" (relays.ts).
     * Not there: none, the host's first, not relay only. A relay's password is in here: the settings are sealed
     * in the account's files, and of the dock's settings only the preferences are told to other pages.
     */
    relays?: Relays;
}
/**
 * The apps whose frame may ask for the camera and microphone until the account says otherwise: NONE. An app is a
 * name on the chain, and no name is trusted with them unasked: the person gives it, app by app, in the dock's
 * settings.
 */
export const MEDIA_DEFAULT: readonly string[] = [];
/** Whether `app`'s frame may ask for the camera and microphone: the account's word, or the default. */
export const mayUseMedia = (settings: Pick<HomeSettings, "media"> | undefined, app: string): boolean => settings?.media?.[app] ?? MEDIA_DEFAULT.includes(app);
/** What a frame of `app` is allowed (its `allow` attribute): the clipboard, and the camera and microphone where the account lets it. */
export const frameAllow = (settings: Pick<HomeSettings, "media"> | undefined, app: string): string => (mayUseMedia(settings, app) ? "clipboard-write; camera; microphone" : "clipboard-write");
/**
 * NO APP FRAME BEFORE THE ACCOUNT'S SETTINGS WERE READ. A frame is made with what the account allows it (the camera
 * and microphone: `frameAllow`), and that cannot be changed on a frame that lives. On a device that has just signed
 * in, the settings are still the defaults until the account's file is read: a frame made by then would lack what
 * the account allowed, until the app's next opening. So what would make a frame WAITS (`run`) until the first read
 * of the file has settled, whichever way (`lift`): read, no file, or not readable now (the device's copy stands,
 * as everywhere). `reset`: another account, nothing of the one before runs. A read that never settles must not keep
 * every app away: the dock lifts the gate itself after `SETTINGS_WAIT_MS` from the first frame that waited.
 */
export const SETTINGS_WAIT_MS = 5000;
export interface FrameGate {
    readonly open: boolean;
    /** Runs `make` now if the settings were read; otherwise once, in the order asked, when they are. */
    run(make: () => void): void;
    lift(): void;
    reset(): void;
}
export const frameGate = (later: (run: () => void, ms: number) => unknown = (run, ms) => setTimeout(run, ms), cancel: (timer: unknown) => void = (timer) => clearTimeout(timer as ReturnType<typeof setTimeout>)): FrameGate => {
    let open = false;
    let waiting: (() => void)[] = [];
    let timer: unknown;
    const gate: FrameGate = {
        get open() {
            return open;
        },
        run(make) {
            if (open) return make();
            waiting.push(make);
            timer ??= later(() => gate.lift(), SETTINGS_WAIT_MS);
        },
        lift() {
            if (timer !== undefined) cancel(timer);
            timer = undefined;
            if (open) return;
            open = true;
            const all = waiting;
            waiting = [];
            for (const make of all) make();
        },
        reset() {
            if (timer !== undefined) cancel(timer);
            timer = undefined;
            open = false;
            waiting = [];
        },
    };
    return gate;
};

/** The apps that may reach the account while closed until it says otherwise: NONE (the person's word, app by app, as above). */
export const REACH_DEFAULT: readonly string[] = [];
/** The most apps the setting names. */
export const MAX_REACH = 64;
/** Whether `app` may reach the account while its page is closed: the account's word, or the default. */
export const mayReachClosed = (settings: Pick<HomeSettings, "reach"> | undefined, app: string): boolean => settings?.reach?.[app] ?? REACH_DEFAULT.includes(app);
/** Whether the dock rings for `app`: the account said so, and the app may reach it while closed (without which nothing arrives to ring for). */
export const mayRing = (settings: Pick<HomeSettings, "reach" | "ring"> | undefined, app: string): boolean => settings?.ring?.[app] === true && mayReachClosed(settings, app);
/** The person's press on "May ring you": on also lets the app reach the account while closed. */
export const withRing = (settings: Pick<HomeSettings, "reach" | "ring"> | undefined, app: string, on: boolean): Pick<HomeSettings, "reach" | "ring"> =>
    on ? { ring: { ...settings?.ring, [app]: true }, reach: { ...settings?.reach, [app]: true } } : { ring: { ...settings?.ring, [app]: false }, reach: { ...settings?.reach } };
/** The person's press on "May reach you when closed": off also stops the app ringing. */
export const withReach = (settings: Pick<HomeSettings, "reach" | "ring"> | undefined, app: string, on: boolean): Pick<HomeSettings, "reach" | "ring"> =>
    on || !settings?.ring?.[app] ? { reach: { ...settings?.reach, [app]: on } } : { reach: { ...settings?.reach, [app]: false }, ring: { ...settings.ring, [app]: false } };
/**
 * A GRANT HOLDS ONLY FOR AN APP THAT IS IN THE ACCOUNT'S DOCK NOW, AND THAT IS ENFORCED WHERE A GRANT IS USED
 * (ring, reach, the camera and microphone; spending limits when they come): every use reads the settings THROUGH
 * `grantsOf(settings, has)`, which leaves out the apps `has` does not name. So an entry that lingers in the file
 * for an app the person took out of the dock is only garbage: it does nothing, for a frame opened by address
 * either, and it is dropped from the file with the next write of the settings.
 *
 * TAKING AN APP OUT OF THE DOCK IS THE PERSON'S PRESS, AND IT ALSO WITHDRAWS WHAT THE APP WAS ALLOWED: where the
 * person does it in this page, and the app has something (`withdrawnOf`), the dock writes the settings without
 * its entries then and says so (`main.ts withdrawFor`). That is a second transaction after the store's own, made
 * only then. The dock writes the file at no other time by itself: where the removal was made elsewhere, or the
 * write did not go through, the entries linger and what follows holds.
 *
 * PUT BACK INTO THE DOCK, AN APP STARTS WITH NO GRANTS: taking it out was the person's "no". The device remembers
 * which apps it saw taken out while they still had entries (`removedNow`; kept on the device, by account) and
 * `has` leaves those out too, until the next write of the settings has dropped their entries.
 * THE LIMIT, left only where the write at the removal did not happen (it failed, or the app was taken out by
 * something other than this dock's page): that memory is this device's. Another device goes by its own dock
 * list: while the app is out of the dock it gives it nothing; but if the app was taken out AND put back before
 * that device next asked the store, and before any device wrote the settings, the lingering entries hold there.
 */
export const grantsOf = (settings: Pick<HomeSettings, "reach" | "ring" | "media"> | undefined, has: (app: string) => boolean): Pick<HomeSettings, "reach" | "ring" | "media"> => {
    const kept = (all: Record<string, boolean> | undefined) => (all ? Object.fromEntries(Object.entries(all).filter(([app]) => has(app))) : undefined);
    const out: Pick<HomeSettings, "reach" | "ring" | "media"> = {};
    for (const key of ["reach", "ring", "media"] as const) {
        const now = settings?.[key];
        if (now && Object.keys(now).some((app) => !has(app))) out[key] = kept(now);
    }
    return out;
};
/**
 * THE APPS THIS DEVICE SAW TAKEN OUT OF THE DOCK WHILE THEY STILL HAD A GRANT'S ENTRY (above). `removed`: what it
 * remembered; `inDock`: the dock as the store said it (not given: the store has not answered, and nothing is
 * added). An app stays remembered for as long as an entry of it is in the settings, in the dock again or not.
 */
export const removedNow = (removed: readonly string[], settings: Pick<HomeSettings, "reach" | "ring" | "media"> | undefined, inDock?: (app: string) => boolean): string[] => {
    const entered = new Set([...Object.keys(settings?.reach ?? {}), ...Object.keys(settings?.ring ?? {}), ...Object.keys(settings?.media ?? {})]);
    return [...entered].filter((app) => removed.includes(app) || (inDock !== undefined && !inDock(app))).sort();
};
/**
 * TAKING AN APP OUT OF THE DOCK ALSO WITHDRAWS WHAT IT WAS ALLOWED (the person's press is read so, 2026-12-13):
 * what `app` actually has now, in the words the dock says it with. Empty: it has nothing, and nothing is written.
 */
export const withdrawnOf = (settings: Pick<HomeSettings, "reach" | "ring" | "media"> | undefined, app: string): string[] => [
    ...(settings?.ring?.[app] === true ? ["ringing you"] : []),
    ...(settings?.reach?.[app] === true ? ["reaching you while it is closed"] : []),
    ...(settings?.media?.[app] === true ? ["the camera and microphone"] : []),
];
/** What the dock says of it, after the app's account. */
export const withdrawnSaid = (what: readonly string[]): string => ` also withdrew what you allowed it: ${what.join(", ")}.`;
/** The key of the device's memory of that, and what is kept under it: account → apps. */
export const REMOVED_KEY = "home.removed";
export const keptRemoved = (text: string | null, account: string): string[] => {
    try {
        const list = (JSON.parse(text ?? "null") as Record<string, unknown> | null)?.[account];
        return Array.isArray(list) ? list.filter(isApp).slice(0, MAX_REACH) : [];
    } catch {
        return [];
    }
};
export const keepRemoved = (text: string | null, account: string, removed: readonly string[]): string => {
    let all: Record<string, unknown> = {};
    try {
        const had = JSON.parse(text ?? "null") as Record<string, unknown> | null;
        if (had && typeof had === "object" && !Array.isArray(had)) all = had;
    } catch {
        // Nothing kept.
    }
    if (removed.length) all[account] = [...removed];
    else delete all[account];
    return JSON.stringify(all);
};
const cleanReach = (value: unknown): Record<string, boolean> | undefined => {
    if (!value || typeof value !== "object" || Array.isArray(value)) return undefined;
    return Object.fromEntries(
        Object.entries(value as Record<string, unknown>)
            .filter((entry): entry is [string, boolean] => isApp(entry[0]) && typeof entry[1] === "boolean")
            .slice(0, MAX_REACH),
    );
};
export const HOME_SETTINGS: HomeSettings = { appearance: "auto" };
/** The device's copy of them, for one account. */
export const settingsKeyOf = (account: string) => `home.settings.v1.${account}`;

/**
 * WHAT OF THE SETTINGS IS KEPT ON THE DEVICE (the copy for the page's first picture; `text` is common-lib
 * settings.ts's document): EVERYTHING BUT `relays`. A relay's password is a secret and no first picture needs it,
 * so the person's servers are only ever in the sealed file and in this page's memory. A copy that left them out
 * also forgets which file it was made equal to (`seen`): the next page then opens the file, where they are.
 */
export const deviceCopy = (text: string): string => {
    try {
        const said = JSON.parse(text) as { values?: Record<string, unknown>; seen?: unknown } | null;
        if (!said || typeof said !== "object" || !said.values || typeof said.values !== "object" || !("relays" in said.values)) return text;
        const { relays: _left, ...values } = said.values;
        const { seen: _seen, ...rest } = said;
        return JSON.stringify({ ...rest, values });
    } catch {
        return text;
    }
};

/** What is taken of settings read from anywhere: each key that is not well made is left to its default. */
export const cleanSettings = (values: Record<string, unknown>): Partial<HomeSettings> => ({
    ...(values.appearance === "dark" || values.appearance === "auto" || values.appearance === "light" ? { appearance: values.appearance } : {}),
    ...(Array.isArray(values.favourites) ? { favourites: [...new Set(values.favourites.filter(isApp))].slice(0, MAX_FAVS) } : {}),
    ...(cleanReach(values.reach) ? { reach: cleanReach(values.reach) } : {}),
    ...(cleanReach(values.ring) ? { ring: cleanReach(values.ring) } : {}),
    ...(cleanReach(values.media) ? { media: cleanReach(values.media) } : {}),
    ...(cleanRelays(values.relays) ? { relays: cleanRelays(values.relays) } : {}),
});

/**
 * "ACCOUNT & KEYS" IN THE DOCK'S FRAME (2026-12-10): the network's sign-in page at its manage step, at the
 * supervisor's host. It is not one of the network's apps (nothing lists it, the dock's supervisor carries nothing for
 * it) and it is the only page of that host the dock frames, at this one address whatever the dock's address says.
 */
export const KEYS_APP = "supervisor";
export const KEYS_NAME = "Account & keys";
export const keysPage = (who: string) => `/sign-in.html?${new URLSearchParams({ step: "manage", app: "home", path: address(KEYS_APP), account: who })}`;

/**
 * Where that page may ask the dock to take the tab (its frame may not navigate it): the sign-in page itself in a
 * tab of its own, the vault's passkey page (where a passkey is always used), or the dock. Nowhere else, and never a
 * page of another host.
 */
/**
 * WHERE THE APP IN FRONT MAY ASK THE DOCK TO TAKE THE TAB (`leave`; its frame may not navigate it): a page of that
 * app's OWN host, which is where a person who opened the app already is, under the address bar's own word for it.
 * For a page an app shows at the top and never in a frame (an invite's accept page). Never another host.
 */
export const appMayLeave = (app: string, href: unknown, where: { protocol: string; host: string }): href is string => {
    if (typeof href !== "string" || href.length > 4096) return false;
    try {
        return new URL(href).origin === originOf(app, where);
    } catch {
        return false;
    }
};

/**
 * The app of THIS network an address names, and the place in it: `https://forum.<network>/c/x` is Forum at `/c/x`.
 * Undefined for anything else (another site, another scheme or port, a host below an app's, the network's own host).
 * For a link a framed page hands to the dock: one that names an app the dock shows is shown IN THE DOCK, whatever
 * window the link asked for (main.ts, "open-link").
 */
export const appAt = (href: unknown, where: { protocol: string; host: string }): { app: string; path: string } | undefined => {
    if (typeof href !== "string" || href.length > MAX_ROUTE) return undefined;
    let to: URL;
    try {
        to = new URL(href);
    } catch {
        return undefined;
    }
    const root = where.host.slice(where.host.indexOf(".") + 1);
    if (to.protocol !== where.protocol || !to.host.endsWith(`.${root}`)) return undefined;
    const app = to.host.slice(0, to.host.length - root.length - 1);
    const path = `${to.pathname}${to.search}${to.hash}`;
    return isApp(app) && isRoute(path) ? { app, path } : undefined;
};

export const keysMayGo = (href: unknown, where: { protocol: string; host: string }): href is string => {
    if (typeof href !== "string" || href.length > 4096) return false;
    let to: URL;
    try {
        to = new URL(href);
    } catch {
        return false;
    }
    if (to.origin === originOf(KEYS_APP, where)) return to.pathname === "/sign-in.html";
    if (to.origin === originOf("vault", where)) return to.pathname === "/passkey.html";
    return to.origin === originOf("home", where);
};

/**
 * WHICH FRAMES ARE SHOWN TO THE PERSON, AND TELLING EACH PAGE SO (README, decision 40). The dock keeps the frame of
 * every app the account opened and draws one: the others are `display: none`, where a browser still tells the page
 * that its document is visible and runs its timers at full rate. Only the dock knows which is in front, so it says:
 * `shown` in its hello to a page, and a `shown` message when that changes.
 *
 * A PAGE IS SHOWN when the dock's own tab is (`visible`: the top document's `visibilityState`; false while the tab
 * is hidden or the installed app is put away) AND its place on the stage is the one in front: an app's page when
 * that app is `active`; an app's approval page, which is put on top of the app that asked, when THAT app is.
 */
export const isShown = (page: { app: string; asked?: { askerApp: string } }, at: { active: string | undefined; visible: boolean }): boolean =>
    at.visible && (page.asked ? page.asked.askerApp : page.app) === at.active;

/**
 * What each page was last told, and so who is told what now: a page hears only a CHANGE (its hello said how it
 * started: `greeted`). `pages`: every frame the dock holds, with whether it is shown now. Returns the pages to tell,
 * each with its new word; a page that has not said hello is told nothing (its hello will say), and one that is gone
 * is forgotten.
 */
export const makeFront = <Id>() => {
    const told = new Map<Id, boolean>();
    return {
        /** The page said hello and was answered with `shown`. */
        greeted: (id: Id, shown: boolean) => void told.set(id, shown),
        changes: (pages: Iterable<readonly [Id, boolean]>): [Id, boolean][] => {
            const out: [Id, boolean][] = [];
            const here = new Set<Id>();
            for (const [id, shown] of pages) {
                here.add(id);
                if (!told.has(id) || told.get(id) === shown) continue;
                told.set(id, shown);
                out.push([id, shown]);
            }
            for (const id of [...told.keys()]) if (!here.has(id)) told.delete(id);
            return out;
        },
    };
};
