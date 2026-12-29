// The dock's own records and addresses (gofractally/psibase#2444): nothing
// here touches the page, so that it is tested without a browser.
//
// THE ADDRESS: `<dock>.<network>/@<app>/<the app's part of the address>`.
// The app's part is its path, query and fragment as the app has them on its
// own host; `/` alone is the desktop.
//
// WHAT IS KEPT, in this origin's local storage, PER ACCOUNT: which apps are
// open, in the order they were opened, where each was (its last route), and
// the welcome it is in the middle of. An account never sees another's. (What
// a device kept of the stars of before is carried as it is: `favs`, below.)

/** An account's name, and so a label of a host name: nothing else is made into an address. */
import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { type Approved, cleanApproved } from "./hosts-core";
import { keptLayout } from "./launcher-kept";
import type { Layout } from "./launcher-layout";

const ACCOUNT = appNamePattern;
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

/**
 * THE PLACE AN ADDRESS OF THE DOCK ITSELF NAMES, as an app's page hands it over (a link in the page to
 * `https://home.<network>/@forum/c/x/t/1/3`, which the dock hears as "the dock, at `/@forum/c/x/t/1/3`"): that app, at
 * that place. Undefined for the dock's own page (`/`), for anything that is not an app's place, and for the dock
 * named inside its own address.
 */
export const placeInDock = (path: unknown): Place | undefined => {
    if (!isRoute(path)) return undefined;
    const cut = path.search(/[?#]/);
    const pathname = cut < 0 ? path : path.slice(0, cut);
    const rest = cut < 0 ? "" : path.slice(cut);
    const mark = rest.indexOf("#");
    const place = parse(pathname, mark < 0 ? rest : rest.slice(0, mark), mark < 0 ? "" : rest.slice(mark));
    return place && place.app !== DOCK ? place : undefined;
};

/** The dock's address for an app's route. */
export const address = (app: string, path = "/") => `/@${app}${isRoute(path) ? path : "/"}`;

/** `https://<app>.<network host>`: the network's host is this page's own host less its first label, port and all. */
export const originOf = (app: string, where: { protocol: string; host: string }) =>
    `${where.protocol}//${app}.${where.host.slice(where.host.indexOf(".") + 1)}`;

/** The most stars that were kept (the stars of before: starred.ts). */
export const MAX_FAVS = 24;

export interface Desk {
    /** The apps that are open, in the order they were opened. */
    open: string[];
    /** Where each was: its last route. */
    routes: Record<string, string>;
    /**
     * THE STARS OF BEFORE, where this device kept them before the account had settings (the network's panel listed
     * "favourite" apps until 2026-12-20; it lists the open apps now, net-panel.ts). NOTHING READS THEM AND NOTHING
     * CHANGES THEM any more: they are carried as they were kept, so that keeping the desk does not take them away.
     */
    favs?: string[];
    /** The welcome this account is in the middle of, if any (`Welcome`, below). */
    welcome?: Welcome;
}

/**
 * Where this device keeps the desks, each by its account's name. FILED BY NETWORK, as each name below that the dock
 * keeps something of an account under (by-network.ts): the page reads and writes it through that door, with the
 * chain's id in the name it is kept under, so a name used on two chains has two desks.
 */
export const STORE_KEY = "home.desk.v1";
type Stored = { v: 1; desks: Record<string, Desk> };

/**
 * A RECORD BY NAME THAT HOLDS ONLY WHAT IS PUT INTO IT (the key is an app's or an account's name). It carries no
 * member by itself, so reading it by a name gives what was kept under that name, or nothing: a plain `{}` carries
 * `constructor`, `toString` and the like, and a name every object carries by itself is no entry. Every record of this
 * file that the dock reads by a name is made here: the desks, a desk's places, the icons the apps told.
 */
const byName = <T>(): Record<string, T> => Object.create(null) as Record<string, T>;
/** An entry of a record that was HANDED IN (the settings as read, what a caller holds): only one of ITS OWN, for the same reason. */
const entryOf = <T>(record: Readonly<Record<string, T>> | undefined, name: string): T | undefined =>
    record !== undefined && Object.prototype.hasOwnProperty.call(record, name) ? record[name] : undefined;

/** A desk with nothing on it: a new one, and nobody's (main.ts, where no account is in use). */
export const emptyDesk = (): Desk => ({ open: [], routes: byName<string>() });

/**
 * WHOSE A DESK IS, as it is kept: a person's own, under their account; and, APART FROM IT, the one they keep while
 * they act as a role, under `<person>/roles/<role>` (roles-core.ts `settingsSlot`: the same place the arrangement of
 * the home screen is kept under). What a person has open as themselves, and where, is not what they have as a role.
 */
const isDeskName = (name: string): boolean => {
    const [person, roles, role, ...more] = name.split("/");
    return isApp(person) && (roles === undefined || (roles === "roles" && role !== undefined && isApp(role) && !more.length));
};

/** What is kept, as read: anything that is not what this file writes is left out. */
export const read = (text: string | null): Stored => {
    const stored: Stored = { v: 1, desks: byName<Desk>() };
    try {
        const raw = JSON.parse(text ?? "null") as { v?: unknown; desks?: unknown } | null;
        if (!raw || raw.v !== 1 || typeof raw.desks !== "object" || raw.desks === null) return stored;
        for (const [account, kept] of Object.entries(raw.desks as Record<string, Partial<Desk> | null>)) {
            if (!isDeskName(account) || !kept) continue;
            const desk = emptyDesk();
            if (Array.isArray(kept.open)) desk.open = [...new Set(kept.open.filter(isApp))];
            if (kept.routes && typeof kept.routes === "object")
                for (const [app, path] of Object.entries(kept.routes)) if (isApp(app) && isRoute(path)) desk.routes[app] = path;
            if (Array.isArray(kept.favs)) desk.favs = [...new Set(kept.favs.filter(isApp))].slice(0, MAX_FAVS);
            const welcome = kept.welcome as Partial<Welcome> | undefined;
            // (The step it stands at, held to the itinerary there is now, and whether it waits: nothing else of what
            // was kept is read. One kept when the itinerary was longer is not kept where it stood past its end.)
            if (welcome && typeof welcome === "object" && Number.isInteger(welcome.at) && welcome.at! >= 0 && welcome.at! <= WELCOME_APPS.length)
                desk.welcome = { at: welcome.at!, ...(welcome.later === true ? { later: true as const } : {}) };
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
 * Each page asks its one question as the account (Profile: a name and a picture) and, whatever was answered, asks
 * the dock for Home (`dock.open("home")`, what a link to Home is): from the app the itinerary stands at, that is
 * "this step is done" and the dock goes on.
 *
 * Kept with the account's desk, on this device: the first time an app is opened as an account the dock sends the
 * tab through the sign-in page and back ("Open <App> as <you>"), and the itinerary goes on where it was.
 *
 * IT NAMES NOBODY: who invited the account, if anybody did, is not the dock's to say, and no page is handed a name.
 * `at`: the step it stands at.
 */
export interface Welcome {
    at: number;
    /**
     * THE NEW ACCOUNT WAS ON ITS WAY SOMEWHERE (`nextAsked`): it was taken there, and the welcome waits. It is offered
     * the next time the person is at the dock's own page, and until then nothing the person does ends it.
     */
    later?: true;
}

/** The welcome, kept for the next time the person is at the dock's own page. */
export const welcomeLater = (welcome: Welcome): Welcome => ({ ...welcome, later: true });

/**
 * WHETHER A WELCOME IS UNDER WAY: its steps are being shown, one after the other. One that only WAITS (`later`) is
 * not: nothing of it is in front, and it keeps nothing of the dock's own from being shown (Settings: main.ts
 * `settingsWanted`).
 */
export const welcomeUnderWay = (welcome: Welcome | undefined): boolean => welcome !== undefined && welcome.later !== true;

/**
 * THE PERSON LEFT THE WELCOME, or it is done (the bar's Home, Settings, an app of their own choosing, Back; the last
 * step): one that is under way is OVER, and nothing of it is kept on the desk. One that only WAITS (`later`) is not
 * ended by where the person goes meanwhile. Says whether one ended: the caller then takes every app off its welcome
 * page (main.ts `endWelcome`).
 */
export const welcomeEnds = (desk: Desk): boolean => {
    if (!desk.welcome || desk.welcome.later) return false;
    delete desk.welcome;
    return true;
};

/**
 * WHETHER THE WELCOME THAT WAITS IS OFFERED AT THIS PLACE (`later`: it waits for the next time the person is at the
 * dock's own page). THAT PAGE IS THE DOCK'S FIRST PAGE, AND SETTINGS IS NOT IT. Settings stands at the dock's own
 * address with a fragment (settings-core.ts `settingsAt`; `place.settings`: the address is that), with no app in
 * front, as the first page does. Taken for the first page, a press on "Settings" showed the welcome's first step
 * and never Settings (gofractally/psibase#3293). A person who asked for Settings is given Settings: the welcome
 * goes on waiting there, and is offered when they are next at the first page.
 * ONLY ONE THAT WAITS: none, and one under way, are not this function's (an itinerary shows its own steps).
 */
export const waitingWelcomeFires = (welcome: Welcome | undefined, place: { settings: boolean }): boolean => welcome?.later === true && !place.settings;

/**
 * THE WELCOME AN ARRIVAL KEEPS (`asked`: what its address asked for, `welcomeAsked`). The account was on its way
 * somewhere (`next`: `nextAsked`, `nextKept`) and is taken there: the welcome waits for the dock's own first page.
 * It was going nowhere: the welcome as asked, whose first step is shown now.
 */
export const arrivalWelcome = (asked: Welcome, next: boolean): Welcome => (next ? welcomeLater(asked) : asked);

/** The app `home` names in a destination: the dock itself, whose own address says which app and where. */
const DOCK = "home";
/** The most of a destination that is read (the sign-up service keeps no more). */
const MAX_NEXT = 1536;

/**
 * WHERE THE NEW ACCOUNT WAS GOING before it signed up: the arrival's `next=<app>/<page in the app>` (one value of the
 * query; the node's sign-up service kept it with the sign-up). `home/@<app>/<page>` is an
 * address of the dock's own: the app and the page it names. Anything else that is not an app and a route: nothing.
 *
 * An address is anybody's to write, and this one gets what any address of the dock's gets: `show`, which opens only
 * an app the account has installed. NOTHING AFTER A `#` IS READ: a private part of a link is never in an address
 * that is sent; `key` is the dock's own place (path and query) under which the tab may have kept one
 * (kept-fragment.ts), where the destination was the dock's.
 */
export const nextAsked = (search: string): (Place & { key?: string }) | undefined => nextOf(new URLSearchParams(search).get("next"));

/**
 * The same for A PLACE OF THE DOCK'S OWN THAT THIS TAB KEPT when it sent the visitor away to sign in
 * (kept-fragment.ts `keptPlaceOf`): where somebody new was going, when the arrival's address says nothing of it
 * (whatever made the account knew no destination for it).
 */
export const nextKept = (place: string | undefined): (Place & { key?: string }) | undefined => (place === undefined ? undefined : nextOf(`${DOCK}${place}`));

const nextOf = (next: string | null): (Place & { key?: string }) | undefined => {
    if (next === null || next.length > MAX_NEXT) return undefined;
    const cut = next.indexOf("#");
    const m = /^([^/]+)(\/.*)$/s.exec(cut < 0 ? next : next.slice(0, cut));
    if (!m || !isApp(m[1])) return undefined;
    if (m[1] !== DOCK) return isRoute(m[2]) ? { app: m[1], path: m[2] } : undefined;
    const query = m[2].indexOf("?");
    const place = query < 0 ? parse(m[2]) : parse(m[2].slice(0, query), m[2].slice(query));
    return place ? { ...place, key: m[2] } : undefined;
};

/** The path every app of the itinerary serves its welcome page at. The dock makes the address; no app names it. */
export const WELCOME_PATH = "/welcome.html";
/** The apps of the itinerary, in its order. */
const WELCOME_APPS: readonly string[] = ["profiles"];

/** The steps, of the apps the account has (`installed`): an app that is not among them is left out. */
export const welcomeSteps = (installed: readonly string[]): Place[] => WELCOME_APPS.filter((app) => installed.includes(app)).map((app) => ({ app, path: WELCOME_PATH }));

/** Whether `path` is an app's welcome page: not a place the dock opens that app at again afterwards. */
export const isWelcomeRoute = (path: string | undefined): boolean => path === WELCOME_PATH || !!path?.startsWith(`${WELCOME_PATH}?`);

/**
 * HOW A WELCOME IS ASKED FOR: the dock's address, `/?welcome`. ANY `welcome` in the query of the dock's first page
 * asks for the one welcome, and NOTHING AFTER IT IS READ: an address is anybody's to write, and what one says of an
 * inviter or an invitation (`/?welcome=<account>&invite=<id>`, as a sign-up by invitation writes it) names nobody
 * to the dock and is handed to no page. The itinerary asked for, or undefined: the address asks for none.
 */
export const welcomeAsked = (pathname: string, search: string): Welcome | undefined => (pathname === "/" && new URLSearchParams(search).has("welcome") ? { at: 0 } : undefined);

/**
 * WHETHER A WELCOME APPLIES IS NOT KNOWN AT ONCE. An arrival that asks for one (`welcomeAsked`: a new account, sent
 * here by what made it) is decided only after it is known which apps are the account's (grid.ts): until then the dock
 * does not know whether its own page or a step's page comes next. "undecided": that time. "decided": it is known (a
 * step was shown, or there is none), and also: nothing asked for a welcome in the first place.
 */
export type WelcomeKnown = "undecided" | "decided";
/**
 * What is known the moment the account is: UNDECIDED only at the dock's own page, where the address asks for a
 * welcome or one is kept for the account (`kept`: the itinerary it was in the middle of, or one that waited for the
 * dock's own page). Any other arrival has nothing to decide.
 */
export const welcomeOnStart = (pathname: string, search: string, kept: Welcome | undefined): WelcomeKnown =>
    pathname === "/" && (welcomeAsked(pathname, search) !== undefined || kept !== undefined) ? "undecided" : "decided";
/**
 * WHAT THE DOCK'S OWN PAGE MAY PAINT while somebody is signed in and no app is in front. THE FIRST THING PAINTED IS
 * THE RIGHT ONE: while the welcome is undecided, the PLAIN GROUND (the bar, and an empty stage: no greeting, no
 * sentence, no tiles), never the landing page for a moment and then a step's page. Once decided: the landing page
 * (a step, where there is one, is an app in front and not this function's).
 * NOT TIMED. And never plain for good: it is decided once the account's list is read, and that reading has an end
 * whatever it finds (grid.ts: a file that could not be read settles too).
 */
export const ownPagePaints = (known: { welcome: WelcomeKnown }): "ground" | "landing" => (known.welcome === "undecided" ? "ground" : "landing");

/**
 * WHETHER THE STAGE STAYS PLAIN FOR AN APP THAT WAITS FOR THE ACCOUNT'S LIST TO BE READ (an address named it on a
 * visit after the first: the list is drawn from this device's copy, and no app is framed from a copy). ONLY UNTIL
 * THE LIST IS READ, which has an end whatever is found (grid.ts): then the app is shown, or the dock's line is.
 */
export const waitsPlain = (known: { pending: boolean; appsRead: boolean; listRead: boolean }): boolean => known.pending && known.appsRead && !known.listRead;

/** The desk kept under `account` (a person's own; or the one they keep in a role, `isDeskName`), made if there was none. */
export const deskOf = (stored: Stored, account: string): Desk => (stored.desks[account] ??= emptyDesk());

export const opened = (desk: Desk, app: string, path?: string) => {
    if (!desk.open.includes(app)) desk.open.push(app);
    if (path !== undefined && isRoute(path)) desk.routes[app] = path;
};

export const closed = (desk: Desk, app: string) => {
    desk.open = desk.open.filter((a) => a !== app);
    delete desk.routes[app];
};

// (THE APPS THAT LEFT THE ACCOUNT'S LIST, and what goes with them from the desk and the stage: what-goes.ts `whatGoes`.
// A page that is loaded would otherwise go on running as the account, behind a gate that only refuses to load it
// again: review 3, "a removed app keeps running". The desk's part of it is `closed`, above.)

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
 * Either way the dock links to no tab of the app's own (arrive.ts `mutedWords`). THERE IS NO "not opened as you yet" (until 2026-12-10 the third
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

/**
 * Where the icons the apps told are kept, for every account of this browser (an app's icon is the app's, not an
 * account's). Filed by network (by-network.ts): an app's name may be another service's on another chain.
 */
export const ICONS_KEY = "home.icons.v1";
export const readIcons = (text: string | null): Record<string, string> => {
    const icons = byName<string>();
    try {
        const raw = JSON.parse(text ?? "null") as Record<string, unknown> | null;
        if (raw && typeof raw === "object") for (const [app, icon] of Object.entries(raw)) if (isApp(app) && isIcon(icon)) icons[app] = icon;
    } catch {
        // None kept.
    }
    return icons;
};

/**
 * WHICH PICTURE STANDS FOR AN APP, in the bar and wherever the dock draws its mark: the listing's own, where the app
 * has one in the store (`listed.icon`); only where it has none, the icon the app's own page told the dock (`told`,
 * by the app's name). Neither: undefined, and the first letter of its name stands in.
 */
export const markPicture = (listed: { icon?: string } | undefined, told: Readonly<Record<string, string>>, app: string): string | undefined => listed?.icon ?? entryOf(told, app);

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
 * THE DOCK COMES BACK BY ITSELF (gofractally/psibase#3208). The node was asked again who this page's host is entered
 * as, and this device's supervisor still does not say the dock's account `who` (`how`: "nobody" or "another").
 * `confirmed`: the node ANSWERED, and named `who`; false: it could not be asked. A browser that keeps a
 * framed page's storage apart has that state after every restart: what the frames under this page had stored is
 * gone, and the cookie and the sign-in pages' own records are not. Then the tab makes the round a sign-in ends
 * with, quietly (common-lib `account.returnQuietly`): it asks nothing, and comes straight back where a question
 * would be needed.
 *
 * - "by-itself": the node confirmed the account, NOBODY is on this device, and no such round was made for this
 *   account in this tab (`mark`, common-lib `account.returnedQuietlyAs`: none, or one that names another account).
 * - "note": the dock says it, with the one press, as before. ANOTHER ACCOUNT on this device is never put right
 *   unasked: who to continue as is the person's to say. And where the round WAS made for this account in this tab
 *   and the device still says nobody (`mark` names `who`), it is not made again: the round could not give what is
 *   missing without a question. The mark is let go as soon as the frame says the account (`account.returnSettled`).
 */
export type ComesBack = "by-itself" | "note";
export const comesBack = (how: Parted, confirmed: boolean, mark: string | null, who: string): ComesBack => (how === "nobody" && confirmed && mark !== who ? "by-itself" : "note");

/**
 * The dock's words for an account whose two keepers differ, and the presses it offers: each a round as that account
 * at the network's sign-in page, at the top, which comes back to the dock's address as it is.
 *
 * - NOBODY ON THIS DEVICE (and the dock did not come back by itself, `comesBack`): a greeting and the one press.
 *   NO LINE EXPLAINS: `hint` is empty, and no paragraph is drawn in its place (`noteLines`). What the round asks
 *   for is the sign-in page's to say, where it asks for it.
 * - ANOTHER ACCOUNT ON THIS DEVICE: who to continue as is the person's to say, and both are offered.
 */
export const partedNote = (who: string, device: string): { said: string; hint: string; presses: { account: string; label: string }[] } =>
    device === ""
        ? {
              said: "Welcome back",
              hint: "",
              presses: [{ account: who, label: `Sign in as ${who}` }],
          }
        : {
              said: `This browser is signed in as ${device}, and this page as ${who}.`,
              hint: `Choose who to continue as. You come straight back here.`,
              presses: [
                  { account: who, label: `Continue as ${who}` },
                  { account: device, label: `Continue as ${device}` },
              ],
          };

/** THE NOTE'S PARAGRAPHS, in order: what is said, and the hint ONLY WHERE THERE IS ONE (an empty hint is not drawn, and no box holds its place). */
export const noteLines = (words: { said: string; hint: string }): { text: string; hint: boolean }[] => [{ text: words.said, hint: false }, ...(words.hint ? [{ text: words.hint, hint: true }] : [])];

/**
 * WHAT THE DOCK KEEPS AS THE ACCOUNT'S SETTINGS (common-lib `settings.ts`: a sealed file of the user's own, with a
 * copy on the device): how things look, which apps are on the home screen, how the person arranged it, and what
 * each app may do.
 * `favourites`: THE STARS OF BEFORE (the apps the person starred, in the order they starred them; absent: they never
 * edited that list). Read for one thing, the order of a home screen that was never arranged (starred.ts `seeded`),
 * and written by nothing.
 */
export interface HomeSettings {
    appearance: "dark" | "auto" | "light";
    /**
     * THE APPS OF THE ACCOUNT'S HOME SCREEN, its own list (grid.ts): app names, in the order they were added; the
     * same on every device of theirs. Absent: the account never added or removed an app, and has the network's
     * starting grid. Present, also empty: THE list. Written by the person's own press alone (`listWith`,
     * `listWithout`); arranging the home screen writes `launcher`, never this.
     */
    apps?: string[];
    favourites?: string[];
    /**
     * "MAY REACH ME WHEN CLOSED", app by app, where the account said so: whether another account's page of that app
     * may reach this account through the introducer while the app's own page is not open here (peer.ts). An app
     * that is not named has the default (`REACH_DEFAULT`). The app's entry goes with the app, in the same write when
     * the person removes it from the home screen (grid.ts `removed`), and dropped on this device where the app is off
     * the account's list otherwise (`goneApps`): added again, it starts as any app does.
     */
    reach?: Record<string, boolean>;
    /**
     * "MAY USE THE CAMERA AND MICROPHONE", app by app, where the account said so: whether the dock lets that app's
     * frame ask the browser for them (the frame's `allow`). The browser still asks the person, for the dock's own
     * site. An app that is not named has the default (`MEDIA_DEFAULT`). The app's entry goes with the app, in the same
     * write when the person removes it from the home screen (grid.ts `removed`), and dropped on this device where the
     * app is off the account's list otherwise (`goneApps`).
     */
    media?: Record<string, boolean>;
    /**
     * "MAY ASK FOR APPROVALS", app by app, where the account said so: `false` for an app whose requests for another
     * app's approval page the person BLOCKED from the dock's bar (arrive.ts `askRuling`). The app is the one whose
     * page asks, not the one whose page would answer. An app that is not named may ask. Only blocked apps are kept
     * here: "Allow again" takes the app's entry out; so does the person removing the app from the home screen, in the
     * same write (grid.ts `removed`); and it is dropped on this device where the dock knows it may not frame the app
     * otherwise (`goneApps`).
     */
    asks?: Record<string, boolean>;
    /**
     * "ASKED AND NOT ALLOWED", app by app: the domains the person pressed "Don't allow" for (hosts-core.ts). The dock
     * does not ask about such a domain again for that app until the person takes the refusal back in Settings.
     * (What the person ALLOWED is not here: it is a line of the supervisor's list, on this device.)
     */
    hostsRefused?: Approved;
    /**
     * THE HOME SCREEN AS THE PERSON ARRANGED IT (launcher-layout.ts): pages of apps and folders, in order; the same
     * on every device of theirs. Absent: never arranged (every app on the first page, in the list's order). It is
     * held to the apps the account has NOW each time it is shown (`reconcile`), and that is never written: only the
     * person's own arranging is (main.ts `drawLauncher`, once when they are done).
     */
    launcher?: Layout;
}
/** Whether `app`'s page may bring up another app's approval page: the account's word (its own entry for the app, `entryOf`); an app that is not named may. */
export const mayAsk = (settings: Pick<HomeSettings, "asks"> | undefined, app: string): boolean => entryOf(settings?.asks, app) ?? true;
/** The setting with `app` blocked. */
export const asksBlocking = (asks: Record<string, boolean> | undefined, app: string): Record<string, boolean> => ({ ...asks, [app]: false });
/** The setting with `app` allowed again: its entry is gone. */
export const asksAllowing = (asks: Record<string, boolean> | undefined, app: string): Record<string, boolean> => Object.fromEntries(Object.entries(asks ?? {}).filter(([name]) => name !== app));
/**
 * WHAT THE ACCOUNT ALLOWED OR REFUSED AN APP GOES WITH THE APP, AND DROPPING IT SIGNS NOTHING (gofractally/psibase#3494;
 * the block: gofractally/psibase#3428). Three of the settings are kept app by app, and each goes on ITS OWN "WHEN"
 * (what-goes.ts `whatGoes` says for which apps it holds now):
 *
 *   `reach`, `media`  "allowed": THE APP IS NOT IN THE ACCOUNT'S LIST, once the list is read. The dock's
 *                     settings show those two switches only for an app of the list: off it nobody could take them back;
 *   `asks`            "blocks": THE DOCK KNOWS IT MAY NOT FRAME THE APP. An app it still frames can still ask, so a
 *                     block on it still means something.
 *
 * THAT IS THE ONE DIFFERENCE (`GOES_ON`); THE WAY IS ONE (`goneApps`). What goes is dropped ON THIS DEVICE: the page's
 * memory, and a note in the device's store for each "when" (`GONE_NOTE`), read again when the account's settings are
 * opened. From then the settings hold without those entries (`now`), one that says no as well: an app the person adds
 * again is one they never decided anything for. THE ACCOUNT'S SETTINGS FILE IS NOT WRITTEN FOR IT: a write is a
 * transaction of the account's, of bytes the vault seals, and the person did nothing here to cause one (their own
 * "Remove" is a write, and takes the app's entries in it: grid.ts `removed`). The drop RIDES THE NEXT WRITE THE PERSON
 * CAUSES (`riding`: each of the three that names a dropped app, without it; a setting that names none is not written),
 * and the notes are cleared with it.
 *
 * WHAT IT DOES NOT HOLD: a device that never read the list without the app (removed and added again between two
 * readings here) drops nothing, and what its copy or the file keeps for the app holds there.
 */
type ByApp = "reach" | "media" | "asks";
/** The three settings that are kept app by app. */
export type AppSettings = Pick<HomeSettings, ByApp>;
/** One of the two "when"s, named as `whatGoes` names the apps it holds for. */
export type GoneWhen = "allowed" | "blocks";
const GOES_ON: Readonly<Record<ByApp, GoneWhen>> = { reach: "allowed", media: "allowed", asks: "blocks" };
const BY_APP = Object.keys(GOES_ON) as ByApp[];
/** The device's note of what was dropped on a "when", an account's own (`noteOf`). (A block's is where it was before the other was kept.) Filed by network: the store handed in is the dock's door (by-network.ts). */
const GONE_NOTE: Readonly<Record<GoneWhen, string>> = { allowed: "home.allowed.gone.v1", blocks: "home.asks.gone.v1" };
const WHENS = Object.keys(GONE_NOTE) as GoneWhen[];
const noteOf = (when: GoneWhen, account: string) => `${GONE_NOTE[when]}.${account}`;
/**
 * EACH OF THE THREE THAT NAMES AN APP OF `gone`, WITHOUT IT: read by its own entries. One that names none is not here,
 * and one the account does not keep is not made. THE ONE TAKING-OUT, for both roads: what is dropped on this device
 * (`goneApps`), and the person's own "Remove", where the one app is gone on both "when"s (grid.ts `removed`).
 */
export const lessGone = (now: AppSettings | undefined, gone: Readonly<Record<GoneWhen, ReadonlySet<string>>>): AppSettings =>
    Object.fromEntries(
        BY_APP.flatMap((key) => {
            const all = Object.entries(now?.[key] ?? {});
            const stay = all.filter(([app]) => !gone[GOES_ON[key]].has(app));
            return stay.length === all.length ? [] : [[key, Object.fromEntries(stay)]];
        }),
    );
/** Where the notes are kept: the device's store, under the account in use (nobody: nothing is noted, and nothing read). */
export type GoneDevice = { account(): string | null | undefined; store(): Pick<Storage, "getItem" | "setItem" | "removeItem"> };
export const goneApps = (device: GoneDevice) => {
    const gone: Record<GoneWhen, Set<string>> = { allowed: new Set(), blocks: new Set() };
    const note = () => {
        const account = device.account();
        if (!account) return;
        try {
            const store = device.store();
            for (const when of WHENS) {
                if (gone[when].size) store.setItem(noteOf(when, account), JSON.stringify([...gone[when]]));
                else store.removeItem(noteOf(when, account));
            }
        } catch {
            // Not noted: the drop holds until this page is loaded again.
        }
    };
    return {
        /** THE ACCOUNT'S SETTINGS WERE OPENED: what this device noted as dropped for it holds from now, and nothing of the account before. */
        read(): void {
            const account = device.account();
            for (const when of WHENS) {
                gone[when].clear();
                if (!account) continue;
                try {
                    const kept: unknown = JSON.parse(device.store().getItem(noteOf(when, account)) ?? "[]");
                    if (Array.isArray(kept)) for (const app of kept) if (isApp(app)) gone[when].add(app);
                } catch {
                    // No note.
                }
            }
        },
        /** THE SETTINGS AS THEY HOLD NOW: without what was dropped. Whatever the page reads of the three, it reads of this. */
        now<T extends AppSettings>(settings: T | undefined): T | undefined {
            return settings && { ...settings, ...lessGone(settings, gone) };
        },
        /** What the page hands the rule (what-goes.ts `Holds`): the apps the settings name AS THEY HOLD NOW, those of each "when" apart. */
        named(settings: AppSettings | undefined): { blocked: string[]; allowed: string[] } {
            const now = { ...settings, ...lessGone(settings, gone) };
            const on = (when: GoneWhen) => [...new Set(BY_APP.filter((key) => GOES_ON[key] === when).flatMap((key) => Object.keys(now[key] ?? {})))];
            return { blocked: on("blocks"), allowed: on("allowed") };
        },
        /** THE RULE SAID WHAT GOES (`whatGoes`): it is dropped here, and noted where any of it is new. */
        drop(goes: Readonly<Record<GoneWhen, readonly string[]>>): void {
            let more = false;
            for (const when of WHENS)
                for (const app of goes[when])
                    if (!gone[when].has(app)) {
                        gone[when].add(app);
                        more = true;
                    }
            if (more) note();
        },
        /** A WRITE THE PERSON CAUSES: what rides it. From here the drop is the settings' own: nothing is held, and the notes are cleared. */
        riding(settings: AppSettings | undefined): AppSettings {
            const rides = lessGone(settings, gone);
            for (const when of WHENS) gone[when].clear();
            note();
            return rides;
        },
    };
};
/**
 * The apps whose frame may ask for the camera and microphone until the account says otherwise: NONE. An app is a
 * name on the chain, and no name is trusted with them unasked: the person gives it, app by app, in the dock's
 * settings.
 */
export const MEDIA_DEFAULT: readonly string[] = [];
/** Whether `app`'s frame may ask for the camera and microphone: the account's word (its own entry for the app, `entryOf`), or the default. */
export const mayUseMedia = (settings: Pick<HomeSettings, "media"> | undefined, app: string): boolean => entryOf(settings?.media, app) ?? MEDIA_DEFAULT.includes(app);
/** What a frame of `app` is allowed (its `allow` attribute): the clipboard, and the camera and microphone where the account lets it. */
export const frameAllow = (settings: Pick<HomeSettings, "media"> | undefined, app: string): string => (mayUseMedia(settings, app) ? "clipboard-write; camera; microphone" : "clipboard-write");
/** The apps that may reach the account while closed until it says otherwise: NONE (the person's word, app by app, as above). */
export const REACH_DEFAULT: readonly string[] = [];
/** The most apps the setting names. */
export const MAX_REACH = 64;
/** Whether `app` may reach the account while its page is closed: the account's word (its own entry for the app, `entryOf`), or the default. */
export const mayReachClosed = (settings: Pick<HomeSettings, "reach"> | undefined, app: string): boolean => entryOf(settings?.reach, app) ?? REACH_DEFAULT.includes(app);
const cleanReach = (value: unknown): Record<string, boolean> | undefined => {
    if (!value || typeof value !== "object" || Array.isArray(value)) return undefined;
    return Object.fromEntries(
        Object.entries(value as Record<string, unknown>)
            .filter((entry): entry is [string, boolean] => isApp(entry[0]) && typeof entry[1] === "boolean")
            .slice(0, MAX_REACH),
    );
};
export const HOME_SETTINGS: HomeSettings = { appearance: "auto" };
/**
 * The device's copy of them, for one account. FILED BY NETWORK (by-network.ts): the same name on another chain is
 * another account, and the settings' first load writes a device's copy into an account that has no file yet.
 */
export const settingsKeyOf = (account: string) => `home.settings.v1.${account}`;
/** The most apps an account's list names. */
export const MAX_APPS = 256;

/** What is taken of settings read from anywhere: each key that is not well made is left to its default. */
export const cleanSettings = (values: Record<string, unknown>): Partial<HomeSettings> => ({
    ...(values.appearance === "dark" || values.appearance === "auto" || values.appearance === "light" ? { appearance: values.appearance } : {}),
    // (The account's list: app names, each once, in their order. What is not a list is no list: the key is left out.)
    ...(Array.isArray(values.apps) ? { apps: [...new Set(values.apps.filter(isApp))].slice(0, MAX_APPS) } : {}),
    ...(Array.isArray(values.favourites) ? { favourites: [...new Set(values.favourites.filter(isApp))].slice(0, MAX_FAVS) } : {}),
    ...(cleanReach(values.reach) ? { reach: cleanReach(values.reach) } : {}),
    ...(cleanReach(values.media) ? { media: cleanReach(values.media) } : {}),
    ...(cleanReach(values.asks) ? { asks: cleanReach(values.asks) } : {}),
    ...(cleanApproved(values.hostsRefused, isApp) ? { hostsRefused: cleanApproved(values.hostsRefused, isApp) } : {}),
    ...(keptLayout(values.launcher, isApp) ? { launcher: keptLayout(values.launcher, isApp) } : {}),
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
 * "ACCOUNT & KEYS" SAID ITS KEYS ARE NOT IN THE DOCK'S FRAME (`keys-not-here`; gofractally/psibase#3338): a browser
 * that keeps a framed origin's storage apart (WebKit, an installed app) shows that frame no session of the sign-in
 * pages, and neither does one whose session ran out. The page draws nothing there. WHAT THE DOCK DOES:
 *
 * - `nothing`: the word was not taken (`taken`: slot.ts `slotKeysNotHere`, which holds that it came from the one
 *   frame the dock opened as its keys view, at that page's origin, with the word of the dock's `keys-open`).
 * - `drop`: taken, and the person has gone elsewhere meanwhile (the view is not in front): the frame is taken away,
 *   nothing more; the view is made anew when it is asked for again. Nobody is taken from what they are looking at.
 * - `round`: taken, with the view in front. THE TAB GOES TO THAT PAGE'S OWN KEYS (common-lib `account.manage`, as
 *   where this device's supervisor is not entered as the dock's account), and THE WAY BACK IS THE PLACE THE PERSON
 *   WAS AT BEFORE (`back`): the dock's address from which the view was opened (`from`: the address the dock had
 *   when it put the view's own there), or the dock's first page where the address itself named the view (typed,
 *   loaded again: there is no place before). Never the view's own address: back there, the frame would say the
 *   same and the tab would leave again. The dock puts `back` in the place of the view's entry in the tab's history
 *   before it leaves, so that Back from that page is the place before too, and not the view.
 */
export type KeysElsewhere = { does: "nothing" } | { does: "drop" } | { does: "round"; back: string };
export const keysElsewhere = (heard: { taken: boolean; inFront: boolean; from: string | undefined }): KeysElsewhere => {
    if (!heard.taken) return { does: "nothing" };
    if (!heard.inFront) return { does: "drop" };
    return { does: "round", back: keysBack(heard.from) };
};
/** The place before the keys view (`keysElsewhere`), for a round the person starts themselves too (the dock's line where the view did not come up). */
export const keysBack = (from: string | undefined): string => (from !== undefined && isRoute(from) && placeInDock(from)?.app !== KEYS_APP ? from : "/");

/**
 * THE DOCK'S OWN LINE ON THE STAGE WHILE "ACCOUNT & KEYS" IS NOT YET SHOWN (the owner: a wait shows progress). Only
 * for that view, in front, for an account whose device agrees:
 *
 * - `opening`: its frame is made and has not answered (`wait`), or the tab is on its way to that page's own keys
 *   (`going`): the line and a bar that moves. Nothing is offered: there is nothing to press.
 * - `failed`: the frame's page never answered (the slot is `silent`: slot.ts; the dock hears no other sign of a
 *   page that did not load in a frame of another origin). Said in words, with the way to the same keys on the
 *   sign-in page (the dock's own round, `keysBack`) and the press that makes the frame anew.
 * - undefined: no line (the view is shown, or its page left: the dock's cover says that).
 */
export type KeysLine = { is: "opening"; said: string } | { is: "failed"; said: string; press: string; again: string };
export const keysLine = (view: { inFront: boolean; going: boolean; cover: "wait" | "left" | "silent" | undefined; framed: boolean }): KeysLine | undefined => {
    if (view.going) return { is: "opening", said: `Opening ${KEYS_NAME}` };
    if (!view.inFront || !view.framed) return undefined;
    if (view.cover === "wait") return { is: "opening", said: `Opening ${KEYS_NAME}` };
    if (view.cover === "silent") return { is: "failed", said: `${KEYS_NAME} could not be opened here.`, press: "Open it on the sign-in page", again: "Try again" };
    return undefined;
};

/**
 * THE HOSTS OF THIS NETWORK THAT KEEP AN ADDRESS OF THEIR OWN (the owner, 2026-12-17: "all apps need to be done within
 * home, not own address"). The node answers a whole-page visit to any other app's host by sending the tab to that
 * app's place in the dock (`home.<network>/@<app>/<path>`), so these are THE ONLY HOSTS OF THE NETWORK the dock ever
 * hands the tab or a new tab to: the dock itself, the sign-in page's host, the vault, and the services a node
 * answers by itself (their names begin `x-`, which the chain keeps for them: `x-admin`, `x-signup`).
 * ONE LIST, said here once: every way out of the dock asks `keepsOwnAddress`. EACH NAME IN IT IS MADE BY A PACKAGE
 * OF THE BASE. An app of a network built on this one is not in it, whatever it is called (`www`, `invite`): no
 * package of the base makes an account of such a name, and whoever comes to hold one has an app like any other,
 * whose page is shown in the dock's frame, under the dock's bar.
 */
export const OWN_ADDRESS: readonly string[] = ["home", "supervisor", "vault"];
export const keepsOwnAddress = (app: string): boolean => OWN_ADDRESS.includes(app) || /^x-[a-z0-9-]+$/.test(app);

/**
 * WHERE THE APP IN FRONT MAY ASK THE DOCK TO TAKE THE TAB (`leave`; its frame may not navigate it): a page of that
 * app's OWN host, and only where that host keeps an address of its own (`keepsOwnAddress`: a page that is shown at
 * the top and never in a frame). Never another host. For every other app a page of its own is a place in the dock
 * (`leaveInDock`), and the tab stays.
 */
export const appMayLeave = (app: string, href: unknown, where: { protocol: string; host: string }): href is string => {
    if (!keepsOwnAddress(app) || typeof href !== "string" || href.length > 4096) return false;
    try {
        return new URL(href).origin === originOf(app, where);
    } catch {
        return false;
    }
};

/**
 * THE SAME ASKING BY AN APP THAT KEEPS NO ADDRESS OF ITS OWN: the place it names, a page of that app's own host, is
 * shown in the dock, in that app's frame. Undefined: the app may leave (`appMayLeave` answers), or the address is not
 * a page of its own host.
 */
export const leaveInDock = (app: string, href: unknown, where: { protocol: string; host: string }): Place | undefined => {
    if (keepsOwnAddress(app)) return undefined;
    const at = appAt(href, where);
    return at && at.app === app ? at : undefined;
};

/**
 * WHERE A LINK THAT ASKS FOR A TAB OF ITS OWN GOES (a framed page hands it to the dock: main.ts, "open-link").
 * - "dock": the address is a place of one of this network's apps (`https://forum.<network>/c/x`, or the dock's own
 *   address for it, `https://home.<network>/@forum/c/x`). An app's own address is never opened: the app is shown in
 *   the dock, or a new tab is opened AT THE DOCK'S ADDRESS for that place (`dockAddress`).
 * - "tab": an ordinary web address, or a host of this network that keeps its own address (`keepsOwnAddress`): a tab
 *   of its own.
 * Undefined: not an address, or of a scheme that is neither `https` nor the dock's own.
 */
export type LinkWay = ({ way: "dock" } & Place) | { way: "tab"; href: string };
export const linkWay = (href: unknown, where: { protocol: string; host: string }): LinkWay | undefined => {
    if (typeof href !== "string" || href.length > MAX_ROUTE) return undefined;
    let to: URL;
    try {
        to = new URL(href);
    } catch {
        return undefined;
    }
    const at = appAt(href, where);
    const place = at?.app === DOCK ? placeInDock(at.path) : at && !keepsOwnAddress(at.app) ? at : undefined;
    if (place) return { way: "dock", ...place };
    return to.protocol === "https:" || to.protocol === where.protocol ? { way: "tab", href: to.href } : undefined;
};

/**
 * THE ADDRESS A NEW TAB IS OPENED AT for `href` (main.ts `ownTab`, the one place the dock opens a tab): the address
 * itself where it is a tab's (`linkWay`), and THE DOCK'S OWN ADDRESS for the place where it names an app's.
 * Undefined: no tab.
 */
export const tabAddress = (href: unknown, where: { protocol: string; host: string }): string | undefined => {
    const way = linkWay(href, where);
    return !way ? undefined : way.way === "tab" ? way.href : dockAddress(way, where);
};

/** The dock's own whole address for an app's place: what a new tab for it is opened at. */
export const dockAddress = (place: Place, where: { protocol: string; host: string }): string => `${where.protocol}//${where.host}${address(place.app, place.path)}`;

/**
 * The app of THIS network an address names, and the place in it: `https://forum.<network>/c/x` is the app at the
 * account `forum`, at `/c/x`.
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

/**
 * Where "Account & keys" may ask the dock to take the tab (its frame may not navigate it): the sign-in page itself in a
 * tab of its own, the vault's passkey page (where a passkey is always used), or the dock. Nowhere else, and never a
 * page of another host. (Each is a host that keeps its own address: `keepsOwnAddress`.)
 */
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

/**
 * THE ACCOUNT'S PANEL, ITS WAYS TO AN ACCOUNT THAT IS NOT IN THE LIST, in the order they are drawn. They are two
 * different things and are worded so that neither is read as the other: MAKING a new account, right under the
 * accounts to switch to, is the rows that make one under an auth service (`make`: those of roles-hooks.ts
 * `makeAccountWays` whose page the dock would frame, `makeWaysDrawn`, handed in by account-ways.ts, where the rows
 * are drawn), each the service's own page shown in the dock, and the only rows with a "＋"; LOGGING IN to an
 * account that exists (the sign-in page, in its own words for it) ends the list.
 * The dock has no row of its own that makes an account: the ways to one are the auth services'.
 */
export type AccountWay = { way: "log-in"; label: string } | { way: "make"; id: string; label: string; app: string; path: string };
export const accountWays = (make: Extract<AccountWay, { way: "make" }>[] = []): AccountWay[] => [...make, { way: "log-in", label: "Log in to another account" }];
