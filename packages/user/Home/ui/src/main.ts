// THE DOCK (gofractally/psibase#2444): one top-level page of
// the network's own, at `home.<network>`, that carries the account, the
// list of apps and the open apps, and runs each app's page in a frame
// under its bar, at `/@<app>/<the app's part of the address>`.
//
// ONE BAR ("the bar", below). The bar across the top is the dock's alone
// and the only bar there is: the network (a button that opens the
// person's favourite apps), which app is open, and the account (a button:
// its name with its fuel as a thin line under it). It shows ONLY WHAT THE
// DOCK AND THE SUPERVISOR KNOW. Nothing a frame says is drawn in it (not
// its title, not its route), and there is no message by which an app
// could put anything there. An app draws no header of its own in its
// frame: where it is and its sections are in its own page. Whatever the
// bar opens DROPS DOWN FROM UNDER IT, on a phone too, and so do the dock's
// notes and another app's approval page.
//
// WHAT THIS PAGE HOLDS: a session, as any app's page does (the node's
// cookie for this host, which the page cannot read; `/common/whoami` says
// whose). No key and no token: signing in, switching and signing out are
// the network's own rounds (the account module), made at the top.
//
// THE DOCK DOES ALL THE MESSAGE PASSING FOR THE APPS IT SHOWS. It holds the
// one frame of the supervisor's host, and each app's page speaks to its own
// plugin through the dock (carry.ts). NOBODY NAVIGATES HERE: when another
// app's plugin needs the person's decision, the supervisor says whose, and
// the dock puts THAT APP'S OWN approval page on top of the app that asked
// and takes it away when it is decided ("asking", below). The dock draws
// the frame around that page and the app's name over it; it never draws
// the question.
//
// WHAT A FRAME MAY SAY, and all of it: its height, its route and title,
// "open app X", "open this address in a tab of its own", "the person
// wants to sign in / switch / manage / sign out", and "a page of another
// network, please" ("another network", below). (Until 2026-12-10 also
// who its own host says is signed in, for one round per app; the dock's
// account now serves every app in it and that word is not acted on:
// "the dock's session serves every app", below.) A frame is known by THE
// WINDOW THIS PAGE CREATED and by the ORIGIN the browser reports for the
// message, never by what the message says; a route is the app's own path
// or nothing; a title is shown cut short. Everything else is ignored.
//
// THE DOCK'S OWN PAGE ("the landing page", below) is what the stage shows
// when no app is in front: the network's name, a search field over the
// apps and the apps this network has, each with the one line the dock's
// list says of it. And THE WELCOME of a new account ("the welcome", below)
// is an itinerary of the dock's: three apps' own welcome pages, one after
// the other, and then that landing page.
import { type Appearance, type Settings, DOCK_APP, DOCK_SETTINGS_PATH, account, keepPreferences, openSettings, preferences } from "@psibase/common-lib/account";

import { type Carried, askedOnce, askingWords, atListing, carriedWords, holdsPresses, keptPlace, mayFrame, mayGoOn, mayPutOnTop, outsideWords, refusedForNotInstalled, refusedWords, signInFirst, waitsForStore } from "./arrive";
import { type Asked, type Carrier, type PageId, CARRIES, startCarrier } from "./carry";
import { type Fact, type Fresh, FRESH_KEY, askListStamp, askSettingsHandle, listStampAsked, keepFresh, keptFresh, listHolds, settingsHold, withList, withSeen, withSettings, withoutSettings } from "./fresh";
import { introLink } from "./intro-link";
import { isAccount, peerRouter } from "./peer";
import { RING_OFF_SAID, pressHold, ringRouter, ringSaid, ringTitle } from "./ring";
import { maySound, ringAloud } from "./ring-sound";
import { schemaCheck } from "./peer-schema";
// (The one list of what each app is called: read as text, as it is written.)
import names from "../../../../../rust/psibase_client_plugin/apps.txt?raw";

import { gatherWith } from "./relay-test";
import { type HostIce, type TestVerdict, NO_HOST_ICE, RELAYS_DEFAULT, WHAT_IT_MEANS, addRelay, iceOf, kindOf, testVerdict } from "./relays";
import { type Desk, type HomeSettings, type Named, deviceCopy, HOME_SETTINGS, MEDIA_DEFAULT, mayUseMedia, frameAllow, cleanSettings, grantsOf, withdrawnOf, withdrawnSaid, removedNow, REMOVED_KEY, keptRemoved, keepRemoved, settingsKeyOf, closed, isWelcomeRoute, welcomeAsked, welcomeSteps, ICONS_KEY, MAX_ROUTE, STORE_KEY, address, appsOf, deskOf, favouritesOf, fuelPercent, isFavourite, isIcon, readIcons, toggleFavourite, whyNotShown, KEYS_APP, KEYS_NAME, appAt, appMayLeave, keysMayGo, keysPage, parted, partedNote, isApp, isRoute, leftTheList, opened, originOf, parse, read, said, widthClass, mayReachClosed, REACH_DEFAULT, isShown, makeFront, frameGate, mayRing, withRing, withReach } from "./desk";
import "./dock.css";
import type { OpenedWindow } from "./opener";
import { invitedBy } from "./invited";
import { type Outside, outsideAddress } from "./outside";
// (The dock as an installed app: the worker, the install, no network. All of it is in that file; it is called in `draw`, in the two panels, and once below them.)
import { brand } from "./brand";
import { networkLabelOf } from "./brand-core";
import { pwa } from "./pwa";
// (The app store: what the dock makes of its answers. Who asks is below, "the store".)
import { type DockApp, type StoreCard, DOCK_KEY, STORE_APP, cardOf, cardsOf, categoriesOf, categoryLabel, dockOf, keepDock, keptDock, namedOf, pageOf, searchOf, storePage } from "./store";

/**
 * What each of the network's own apps is called: the one list every client reads (the landing page, the Terminal
 * and clpsi read the same file), so a person reads the same name everywhere. IT PUTS NOTHING IN A DOCK: the app
 * store alone says which apps are an account's. It names a pre-added app that has no listing yet (`dockOf`).
 */
const CANDIDATES: readonly Named[] = appsOf(names);
type App = DockApp;

const here = { protocol: location.protocol, host: location.host };

/**
 * A CONNECTION OPENED AHEAD to the host of an app of this network whose frame the dock is about to make: the
 * supervisor's (every dock needs it), and the app this address names. Only the connection: nothing is asked of the
 * host, nothing of the app is loaded or framed, and whether it MAY be framed is decided where it always is (`show`).
 * It saves the frame's document the round trip of opening one (more where the line is encrypted).
 */
const ahead = new Set<string>();
const connectAhead = (app: string) => {
    const to = originOf(app, here);
    if (ahead.has(to)) return;
    ahead.add(to);
    const link = document.createElement("link");
    link.rel = "preconnect";
    link.href = to;
    document.head.append(link);
};
connectAhead("supervisor");
{
    const first = parse(location.pathname, location.search, location.hash);
    if (first) connectAhead(first.app);
}
/**
 * The network's PROVEN name, an account name, where it has one (asked of the supervisor once somebody is signed in).
 * What the bar shows first is the name AS PEOPLE READ IT, with the network's logo, where its profile document says
 * them (brand.ts; README, decision 42): the dock's own reading, signed in or not.
 */
let networkName: string | undefined;
/** The network's host, without the port: what the header shows where the network has no name. */
const NETWORK = location.hostname.slice(location.hostname.indexOf(".") + 1);
const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

// ---------------------------------------------------------------------
// What is kept.

const stored = read(localStorage.getItem(STORE_KEY));
const save = () => {
    try {
        localStorage.setItem(STORE_KEY, JSON.stringify(stored));
    } catch {
        // Not kept.
    }
};

/** Who is signed in to the dock: every frame is this account's. The node's word (this host's session). */
let who: string | null = null;
/**
 * Who the supervisor's frame says the dock is entered as ON THIS DEVICE ("": nobody; undefined: it has not said
 * since the dock started as `who`). It is what every app's page here acts through (carry.ts, top).
 */
let device: string | undefined;
/**
 * THE TWO DIFFER, and the node, asked again, still says `who`: this device's supervisor is entered as `apart`
 * ("": nobody). NO APP IS SHOWN while it is so (an app's page could only run as somebody else, or as a visitor with
 * a "Sign in" of its own, under this account's name); the dock says it and offers the press that puts it right
 * (desk.ts `parted`). Undefined: they agree, or it is not known yet.
 */
let apart: string | undefined;
let desk: Desk = { open: [], routes: {} };
/**
 * THE DOCK'S APPS: the account's own, as the app store has them on chain (the apps the network pre-adds for
 * everybody, less those the account removed, then those it added: README, decision 36). ON A NETWORK THAT HAS THE
 * STORE THE STORE ALONE SAYS: nothing else puts an app in the dock or lets one be opened.
 * (apps.txt gives only the NAME of a pre-added app that has no listing yet: `dockOf`.)
 */
let apps: App[] = [];
/** Whether the account's apps are known (an empty list is then "none", not "not known yet"). */
let appsRead = false;
/** Whether the store has answered the account's apps since the dock started as it (until then `apps` is the device's copy of its last answer, or not known). */
let dockRead = false;
/** Every app the store has named to the dock since it started as the account (cards of its list, featured, the account's own): they may be opened, in the dock or not. */
const storeKnown = new Map<string, App>();
/** The accounts the store was asked about by name, for an address that names an app outside the dock (`show`). */
const storeAskedOf = new Set<string>();
/** The requests that wait for the store's answer about an app it was asked of by name (arrive.ts `askedOnce`): the newest per app. */
const storeAsking = askedOnce<{ path: string | undefined; push: boolean; asker?: string; how?: Carried["how"] }>();
/** The app in front; undefined: the desktop. */
let active: string | undefined;
/** Whether `app` is one of this network's apps the dock lists. The dock frames no other account's site, whatever its address names. */
const isListed = (app: string) => apps.some((a) => a.app === app) || storeKnown.has(app) || app === STORE_APP;
/** Whether `app` is in the account's dock (its own list: what the network's panel and the favourites are of). */
const inDock = (app: string) => apps.some((a) => a.app === app);
/**
 * WHAT THE DOCK MAKES A FRAME FOR: an app the account HAS INSTALLED (its own list), the store, and "Account & keys"
 * (arrive.ts `mayFrame`; README, decision 45). An app the store lists that the account has not installed is never
 * framed: its page in the store is shown instead (`show`, "carried").
 */
const mayShow = (app: string) => mayFrame({ app, inDock: inDock(app) });
/**
 * WHERE THE PERSON WAS GOING when the dock took them to the store's page of an app they have not installed
 * (arrive.ts). The dock's own record, in this page's memory: no page is told it and none can change it. Said in the
 * dock's line over the store's page (`drawCarried`); gone when the person says "Not now", goes anywhere else, or the
 * account changes; and gone on to when the account's list, read again from the store, has that app (`readDock`).
 */
let carried: (Carried & { who: string }) | undefined;
/** An address that names an account that is not one of the dock's apps: said in a line, with no frame. */
let stray: { app: string; path: string } | undefined;
/** What the address asked for before the network's apps were known. */
let pending: { app: string; path: string | undefined; push: boolean; asker?: string; how?: Carried["how"] } | undefined;
/** How long the approval page that was just put on top takes no press: a press already on its way is not its answer. */
const ASK_HOLD_MS = 1200;
/** app → its frame, for the account signed in. */
const frames = new Map<string, HTMLIFrameElement>();
/**
 * EVERY frame of an app's page the dock made, by a number of the dock's own: an app's page on the stage, and an
 * app's approval page on top of another (`asked`: what it was put up for). A message is taken from a window that
 * is one of these, at that app's origin, and from no other.
 */
type Shown = { app: string; frame: HTMLIFrameElement; asked?: Asked };
const pages = new Map<PageId, Shown>();
let nextPage = 1;
const pageOfFrame = (frame: HTMLIFrameElement) => [...pages].find(([, shown]) => shown.frame === frame)?.[0];
/**
 * SHOWN TO THE PERSON OR NOT (README, decision 40; desk.ts `isShown`). Every frame is kept while the account is
 * signed in and only the one in front is drawn; a page that is not drawn is still told by its browser that it is
 * visible. So the dock tells each page: in its hello, and here whenever that changes (another app in front, the
 * desktop, this tab hidden or shown again, the installed app put away). common-lib's `dock.visible()` is how a page asks.
 */
const front = makeFront<PageId>();
const shownNow = (page: Shown) => isShown(page, { active, visible: document.visibilityState === "visible" });
const tellShown = () => {
    for (const [id, shown] of front.changes([...pages].map(([id, page]) => [id, shownNow(page)] as const))) {
        const page = pages.get(id);
        page?.frame.contentWindow?.postMessage({ dock: 1, type: "shown", shown }, originOf(page.app, here));
    }
};
document.addEventListener("visibilitychange", tellShown);
const forget = (frame: HTMLIFrameElement | undefined) => {
    const id = frame && pageOfFrame(frame);
    if (id === undefined) return;
    carry?.gone(id);
    peer.gone(id);
    rings.gone(id);
    pages.delete(id);
};
/** app → what the app last said of itself. */
const titles = new Map<string, string>();
/** app → how tall the app's page last said it is (see "height", below). */
const heights = new Map<string, number>();
/**
 * The apps whose page did not come up in its frame (`HELLO_WAIT_MS`): said by the dock, with a tab of its own as the
 * way. NOT a matter of who the app's own host is entered as: THE DOCK'S SESSION SERVES EVERY APP IN IT (README,
 * decision 2), no app is "opened as" the account, and nothing a page says of its host's session is acted on.
 */
const silent = new Set<string>();
/** The apps whose page, in its frame, has said hello since it last loaded. */
const greeted = new Map<string, number>();
/**
 * How long a frame's document may be loaded without a word before the dock says the app cannot open here. A host
 * that refuses the dock (a browser that does not say which page asks: desk.ts `whyNotShown`), an app whose policy
 * does not let the dock frame it, or a node from before 2026-12-10 that sends a frame without a session at the
 * app's host to the sign-in page: the frame is then an empty box that says nothing, and this is how the dock knows.
 */
const HELLO_WAIT_MS = 2500;

/** A tab of its own for an ordinary web address; the new page gets no hold on this one. */
const ownTab = (href: string) => {
    try {
        const to = new URL(href);
        if (to.protocol === "https:" || to.protocol === location.protocol) window.open(to.href, "_blank", "noopener,noreferrer");
    } catch {
        // Not an address.
    }
};

/**
 * THE APP IN FRONT ASKS FOR ANOTHER APP (a plain link to it, `dock.open`): it is shown IN THE DOCK if the account
 * has it installed. One the store lists that the account has NOT installed is never opened for a page's asking (a
 * page can ask with nobody pressing anything): the dock shows that app's page in the store and keeps the place
 * (`show`; README, decision 45). An app the dock has not heard of yet is asked of the store, once;
 * what the store does not list is not an app of this network's dock: it gets a tab of its own while the press that
 * asked is fresh, and the dock's line with a link where the press was spent on asking the store.
 */
const openFor = (asker: string, app: string, path: string | undefined) => {
    // (Listed; or not asked of the store yet, or being asked now: `show` asks it once and keeps the newest request
    // while the answer is on its way. A SECOND REQUEST MEANWHILE IS NOT "the store does not list it": no tab.)
    if (isListed(app) || (carry && (!storeAskedOf.has(app) || storeAsking.waits(app)))) return show(app, path, true, asker);
    ownTab(`${originOf(app, here)}${path ?? "/"}`);
};

const appOf = (name: string): Named | undefined =>
    apps.find((a) => a.app === name) ?? storeKnown.get(name) ?? CANDIDATES.find((a) => a.app === name) ?? (name === STORE_APP ? { app: STORE_APP, name: "App Store", about: "" } : undefined) ?? (name === KEYS_APP ? { app: KEYS_APP, name: KEYS_NAME, about: "" } : undefined);

// ---------------------------------------------------------------------
// Frames.

const frameFor = (app: string, path: string): HTMLIFrameElement => {
    const had = frames.get(app);
    if (had) return had;
    const frame = document.createElement("iframe");
    // The app keeps its own origin (and with it its own session and storage); it cannot navigate this tab or open
    // windows. Downloads are the file store's.
    frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-forms allow-downloads");
    // (The camera and microphone only for an app the account lets have them: desk.ts `frameAllow`. Read as the frame
    // is made: a change of the setting holds from the next time the app's frame is made.)
    frame.setAttribute("allow", frameAllow(grants(), app));
    frame.dataset.app = app;
    // NOT SHOWN UNTIL ITS PAGE HAS SAID HELLO (dock.css): a page takes the person's scheme as its library starts,
    // which is when it says hello, and until then its box could be the other scheme's inside this shell.
    // The stage behind it is the dock's own ground. (A page that never says hello is shown as it is, with the
    // dock's note over it, when the wait runs out.)
    frame.dataset.waiting = "1";
    frame.title = appOf(app)?.name ?? app;
    frame.src = `${originOf(app, here)}${path}`;
    pages.set(nextPage++, { app, frame });
    frame.addEventListener("load", () => {
        // (A page says hello as its script starts, which is BEFORE its `load`: a hello just heard is this document's.)
        const loadedAt = Date.now();
        setTimeout(() => {
            if (frames.get(app) !== frame || (greeted.get(app) ?? 0) > loadedAt - 10_000 || silent.has(app)) return;
            silent.add(app);
            delete frame.dataset.waiting;
            if (app === active) draw();
        }, HELLO_WAIT_MS);
    });
    $("stage").append(frame);
    frames.set(app, frame);
    return frame;
};

const pageOfWindow = (source: MessageEventSource | null): (Shown & { id: PageId }) | undefined => {
    for (const [id, shown] of pages) if (shown.frame.contentWindow === source) return { id, ...shown };
    return undefined;
};

const tell = (app: string, message: object) => frames.get(app)?.contentWindow?.postMessage({ dock: 1, ...message }, originOf(app, here));

/** The one supervisor for every app here, and what it carries (carry.ts). Made when somebody is signed in. */
let carry: Carrier | undefined;

// ---------------------------------------------------------------------
// THE PEER INTRODUCER (peer.ts): the dock is the router and the witness of the app.
//
// The account's one connection to this node's introducer is the dock's (intro-link.ts), opened with a ticket the
// supervisor's frame asks for (carry.ts `ticket`). An app's page reaches it through the dock and names no app:
// the app is the frame the message came from (`pageOfWindow`, below). No transaction is made anywhere here.

/** Whether the dock may act for its account now: signed in, and this device's supervisor says the same account. */
const peerReady = () => !!who && !!carry && apart === undefined && device === who;
/** This network's own origin (the dock's host less its first label): the provider an account that names none is asked at. */
const ownProvider = () => `${here.protocol}//${here.host.slice(here.host.indexOf(".") + 1)}`;
/**
 * WHAT THE PERSON'S HOST OFFERS: a relay's addresses and an hour's credential for this account (the door
 * `GET /v1/ice` of the host's x-files, `HostStore.ice()` of the store library; relays.ts `HostIce`). The hosts of
 * the person's list that offer a relay are asked in order, and the first that answers is the one.
 * NOT ASKED TODAY (common-lib `ICE_SERVERS_LIVE` is false): the door needs a host session, and only the Files
 * plugin can open one, for the app `ipfs`; the dock cannot open one for itself until the hosts' session module is
 * shared. Until then the answer is "none, and nothing failed". The one place it will be asked.
 */
const hostIce = async (): Promise<HostIce> => NO_HOST_ICE;
/** An app's page is loaded behind what is in front, for what the dock holds for it (the introducer's `wake`). */
function wakeApp(app: string): void {
    if (!peerReady() || !inDock(app) || frames.has(app)) return;
    // (As any frame: not before the account's settings were read.)
    if (!settingsGate.open) {
        const as = who;
        return void settingsGate.run(() => void (who === as && wakeApp(app)));
    }
    const route = desk.routes[app];
    frameFor(app, route && !isWelcomeRoute(route) ? route : "/");
    draw();
}

const CONTACTS_APP = "contacts";
const peer = peerRouter({
    who: () => (peerReady() ? who : null),
    tell: (id, message) => {
        const shown = pages.get(id);
        shown?.frame.contentWindow?.postMessage(message, originOf(shown.app, here));
    },
    serves: (app) => apart === undefined && isListed(app),
    // (Only an app in the account's own dock: one it removed, or never added, reaches nobody while closed.)
    reachClosed: () => (peerReady() ? apps.map((a) => a.app).filter((app) => mayReachClosed(grants(), app)) : []),
    // THE STUN AND TURN SERVERS A DIRECT CONNECTION MAY TRY: the host's and the person's own, merged (relays.ts).
    ice: async () => iceOf(settings?.get().relays, await hostIce()),
    // THE ACCOUNT'S CONTACTS are on its device, kept by the Contacts app's plugin: asked as that app's view, through
    // the one supervisor, as the bar's figures are (carry.ts `ask`). An account without the app has no contacts here.
    isContact: async (other) => {
        if (!carry || !isListed(CONTACTS_APP)) return false;
        const found = (await carry.ask(CONTACTS_APP, "contact", { account: other })) as { account?: unknown } | null;
        return !!found && found.account === other;
    },
    // WHERE AN ACCOUNT IS ASKED FOR: the node its public profile names (Profiles `provider`), read from this node.
    // None named, or this node: here.
    providerOf: async (other) => {
        if (!isAccount(other)) return undefined;
        const reply = await fetch("/proxy/profiles/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: `{ provider(account: "${other}") }`, cache: "no-store" });
        if (!reply.ok) return undefined;
        const named = ((await reply.json()) as { data?: { provider?: unknown } }).data?.provider;
        return typeof named === "string" && named && named !== ownProvider() ? named : undefined;
    },
    // WHAT AN APP MAY SEND IS WHAT ITS PUBLISHED MESSAGE SCHEMA NAMES (peer-schema.ts): the schema is the file
    // `/message-schema` of the app's own site, read once an app a session.
    schema: schemaCheck({
        fetch: async (app) => {
            const reply = await fetch(`${originOf(app, here)}/message-schema`, { cache: "no-store" });
            if (reply.status === 404) return null;
            if (!reply.ok) throw new Error(`${app}: /message-schema: ${reply.status}`);
            // (A site kept as a page answers an unknown path with its page: that is no schema, and reads as none.)
            return new Uint8Array(await reply.arrayBuffer());
        },
        codec: () => import("./peer-schema-codec").then((m) => m.schemaCodec),
        now: () => Date.now(),
        warn: (text) => console.warn(text),
    }),
    link: (provider, delivery, opened) => {
        const as = who ?? "";
        return introLink({
            as,
            ticket: () => (carry && peerReady() && who === as ? carry.ticket(as, provider) : Promise.reject(new Error("the supervisor is not this account's yet"))),
            open: (url) => new WebSocket(url) as unknown as import("./intro-link").SocketLike,
            // (psio, which packs the records, is most of what the introducer weighs: loaded when the dock first connects.)
            codec: () => import("./intro-codec").then((m) => m.introCodec),
            delivery,
            opened,
            later: (run, ms) => {
                const timer = window.setTimeout(run, ms);
                return () => window.clearTimeout(timer);
            },
        });
    },
    // THE APP'S PAGE IS LOADED BEHIND WHAT IS IN FRONT: nothing the person is looking at moves. It is one of the
    // account's apps, at its first page (or where it was), and it is brought forward only by the person.
    wake: (app) => wakeApp(app),
    changed: () => {
        if (panel === "intro" && peer.held().length === 0) closePanel();
        drawTop();
        drawPanels();
    },
    now: () => Date.now(),
    later: (run, ms) => {
        const timer = window.setTimeout(run, ms);
        return () => window.clearTimeout(timer);
    },
    random: (n) => crypto.getRandomValues(new Uint8Array(n)),
});

const unloadAll = () => {
    endAsking(false);
    closeOutside();
    for (const frame of frames.values()) {
        forget(frame);
        frame.remove();
    }
    frames.clear();
    titles.clear();
    heights.clear();
    silent.clear();
    greeted.clear();
};

// ---------------------------------------------------------------------
// What this device remembers, and whether the chain says it still holds (fresh.ts).

/** The Files app, whose public query says a file's handle. */
const FILES_APP = "ipfs";
/** What is remembered for the dock's account. */
let fresh: Fresh = {};
/** The store's stamp said, since the dock started as this account, that the device's copy of the list still holds. */
let listHeld = false;
/** The settings file's handle said the same of the device's copy of the settings. */
let settingsHeld = false;
/** The latest block of an answer this page has RECEIVED from the node itself: what a copy read after it is no older than. */
let seenNow: number | undefined;
/** Settled when the node has said its block to this dock, as this account (or could not be asked). */
let blockKnown: Promise<void> = Promise.resolve();
/** The settings file's handle as the node last said it to this page. */
let lastHandle: Fact<string> | undefined;
const keepFreshNow = () => {
    if (!who) return;
    try {
        localStorage.setItem(FRESH_KEY, keepFresh(localStorage.getItem(FRESH_KEY), who, fresh));
    } catch {
        // Not kept: the next opening goes the long way.
    }
};
/** An answer of the node came to this page at `block`. */
const sawBlock = (block: number | undefined) => {
    if (block === undefined) return;
    if (seenNow === undefined || block > seenNow) seenNow = block;
    const next = withSeen(fresh, block);
    if (next !== fresh) {
        fresh = next;
        keepFreshNow();
    }
};
const pageFetch = (url: string, init: RequestInit) => fetch(url, init);
const askHandle = async (): Promise<Fact<string> | undefined> => {
    const as = who;
    if (!as) return undefined;
    const got = await askSettingsHandle(pageFetch, `/proxy/${FILES_APP}`, as, `/apps/${DOCK_APP}/${SETTINGS_NAME}`);
    if (who !== as) return undefined;
    if (got) lastHandle = got;
    sawBlock(got?.block);
    return got;
};

// ---------------------------------------------------------------------
// Showing.

/**
 * Shows `app` at `path` (its last route if none is given). `push`: a new entry in the tab's history. `asker`: the app
 * whose page asked for it, if one did.
 *
 * EVERY WAY AN APP COMES TO THE FRONT GOES THROUGH HERE (the tab's address, Back and Forward, a row of the dock's
 * own, another app's page), and so does the one rule: ONLY AN APP THE ACCOUNT HAS INSTALLED IS FRAMED.
 */
const show = (app: string, path: string | undefined, push: boolean, asker?: string, how?: Carried["how"]): void => {
    if (!who || !isApp(app)) return;
    // Which apps this network has is not known yet: shown when it is.
    // (Or the list is only this device's copy of the store's last answer: NO APP IS FRAMED FROM THE COPY. What was
    // asked for waits for the store's answer and is shown through here again, by the list as it is now: `known`.)
    // (THE STORE'S STAMP may have said that the copy still holds, fresh.ts: then the copy is the store's answer.)
    if (!appsRead || waitsForStore(app, dockRead || listHeld)) {
        pending = { app, path, push, ...(asker ? { asker } : {}), ...(how ? { how } : {}) };
        // (The list is drawn already, from the device's copy: the landing page is not flashed under an app's address.)
        return void (appsRead && draw());
    }
    // A WELCOME STANDS AT THIS APP, and the address names the app alone: it is that step's page ("the welcome", below).
    const step = welcomeStep();
    if (step?.app === app && (path === undefined || path === "/")) path = step.path;
    // (A welcome page left behind by an itinerary that is over is not where the app is opened again.)
    else if (path === undefined) dropWelcomePage(app);
    // ("Account & keys" has one page, whatever the address says: desk.ts `keysPage`.)
    const keys = app === KEYS_APP;
    const route = keys ? "/" : (path ?? desk.routes[app] ?? "/");
    // ONLY AN APP THE ACCOUNT HAS INSTALLED IS SHOWN (README, decision 45). No frame is made for any other, nothing
    // of it is loaded, it is told nothing and entered as nobody.
    if (!mayShow(app)) {
        // WHETHER THE STORE LISTS IT is asked of the store's own plugin, about that one account, once.
        // (A SECOND REQUEST WHILE THE ANSWER IS ON ITS WAY takes the first one's place and waits with it: it is not
        // taken for "the store does not list it". arrive.ts `askedOnce`.)
        if (!storeKnown.has(app) && carry && storeAsking.waits(app)) return void storeAsking.want(app, { path, push, ...(asker ? { asker } : {}), ...(how ? { how } : {}) });
        if (!storeKnown.has(app) && carry && !storeAskedOf.has(app)) {
            storeAskedOf.add(app);
            storeAsking.want(app, { path, push, ...(asker ? { asker } : {}), ...(how ? { how } : {}) });
            const as = who;
            const again = () => {
                if (who !== as) return;
                const wanted = storeAsking.take(app);
                // (Only if the person is still where they asked from: the asking app in front, or no app.)
                if (wanted && (wanted.asker ? active === wanted.asker : !active)) show(app, wanted.path, wanted.push, wanted.asker, wanted.how);
            };
            return void carry.ask(STORE_APP, "app", { account: app }).then((answer) => {
                const card = cardOf((answer as { card?: unknown } | null)?.card);
                if (card) noteCards([card]);
                again();
            }, again);
        }
        // LISTED, AND NOT INSTALLED: the app's own page IN THE STORE, where the person may add it; the dock keeps
        // where they were going, says it over that page, and goes on if the app is added (`readDock`).
        if (storeKnown.has(app)) {
            // (THE PLACE KEPT IS THE PLACE SHOWN, WHOLE: one too long to show is not kept. arrive.ts `keptPlace`.)
            carried = { app, ...keptPlace(route), who, ...(asker ? { asker } : {}), ...(how && !asker ? { how } : {}) };
            // (Brought up by something other than the person's own press on the dock: the store's page takes no
            // press for a moment. `holdCarried`.)
            if (holdsPresses(carried)) holdCarried();
            // (An address that named the app: this entry of the tab's history becomes the store's page of it, so
            // that a reload or Back never asks for the app again by itself.)
            if (!push) history.replaceState(null, "", address(STORE_APP, storePage(app)));
            return show(STORE_APP, storePage(app), push);
        }
        // NOT IN THE STORE AT ALL: any other account's site named by an address gets a line saying so and a link
        // to a tab of its own: no frame, nothing told, nothing kept.
        carried = undefined;
        stray = { app, path: route };
        active = undefined;
        drawDesktop();
        return draw();
    }
    // (The person is going somewhere else than the store's page of the app a place is kept for: it is let go.)
    if (carried && (app !== STORE_APP || (path !== undefined && !atListing(path, carried.app)))) carried = undefined;
    stray = undefined;
    // (The person went somewhere while another app waited for the store's answer: that one no longer comes up.)
    pending = undefined;
    if (refused && app !== refused.askerApp) refused = undefined;
    active = app;
    const url = placeOf(app, route);
    if (push && url !== `${location.pathname}${location.search}${location.hash}`) history.pushState(null, "", url);
    opened(desk, app, route);
    // (While this device's supervisor is not entered as the dock's account: the app keeps its place and its address,
    // the dock's note is over it, and no page is loaded.)
    if (apart !== undefined) {
        save();
        return draw();
    }
    // NOT BEFORE THE ACCOUNT'S SETTINGS WERE READ (desk.ts `frameGate`): the frame is made with what the account lets
    // the app have, and a frame made from this device's defaults would lack it until the app's next opening. The
    // app is in front and has its address meanwhile; its page comes when the read has settled.
    if (!frames.has(app) && !settingsGate.open) {
        const as = who;
        save();
        draw();
        return void settingsGate.run(() => void (who === as && active === app && show(app, path, false)));
    }
    const loaded = frames.has(app);
    // THE APP'S PAGE IS LOADED AT ONCE, as the dock's account: no round, no press, whoever the app's own host is
    // entered as or nobody (README, decision 2).
    frameFor(app, keys ? keysPage(who) : route);
    // Loaded already and asked for another place: the app is told, and goes there itself.
    if (loaded && path !== undefined && !keys) tell(app, { type: "route", path });
    save();
    draw();
    keyboardTo(app);
};

/**
 * THE STORE'S PAGE TAKES NO PRESS FOR A MOMENT when it comes up with the dock's line at somebody else's bidding (an
 * address, another app's page: arrive.ts `holdsPresses`): a page that sent the person here chose the moment, and a
 * press already on its way must not land on the store's "Add". The stage's frames get no pointer meanwhile
 * (dock.css `body[data-carried-hold]`), and the store's frame is not handed the keyboard until it is over.
 */
let carriedHeld = 0;
const holdCarried = () => {
    clearTimeout(carriedHeld);
    document.body.toggleAttribute("data-carried-hold", true);
    const at = document.activeElement;
    if (at instanceof HTMLIFrameElement) at.blur();
    carriedHeld = window.setTimeout(() => {
        carriedHeld = 0;
        document.body.toggleAttribute("data-carried-hold", false);
        if (active) keyboardTo(active);
    }, ASK_HOLD_MS);
};

/**
 * THE APP IN FRONT HAS THE KEYBOARD (2026-12-10). The dock hands its frame the focus when the person brings the app
 * to the front, and again when the app's page says it is there (its hello), as it already does for an approval page.
 * A browser lets a framed page of another site move the focus to one of its own fields only while its frame HAS the
 * focus (or the person has just pressed in it), so without this a page that asks for the focus as it opens is
 * refused: the Terminal's prompt (the browser wrote "focus-without-user-activation is not allowed" to the console
 * on every load), the Resources page's "Get resources" section when it is opened by its address.
 * NOT while the person is in something of the dock's own (a panel, a note, another app's approval): nothing is
 * taken from them. And only for the app in front: a page that is not shown never gets the keyboard this way.
 * ALTERNATIVE NOT TAKEN: `allow="focus-without-user-activation"` on the frames. That lets EVERY app's page take
 * the focus whenever it likes, an app in the background too, so that what a person types could go to a page they
 * are not looking at.
 */
const keyboardTo = (app: string) => {
    if (app !== active || panel || asking || stray || apart !== undefined || carriedHeld) return;
    const frame = frames.get(app);
    const at = document.activeElement;
    if (!frame || at === frame) return;
    if (at instanceof HTMLElement && at !== document.body && !(at instanceof HTMLIFrameElement) && !$("top").contains(at)) return;
    try {
        frame.focus({ preventScroll: true });
    } catch {
        // A browser that does not let a frame be focused: the person presses in the page.
    }
};

const showDesktop = (push: boolean) => {
    active = undefined;
    carried = undefined;
    pending = undefined;
    refused = undefined;
    if (stray) {
        stray = undefined;
        drawDesktop();
    }
    if (push && location.pathname !== "/") history.pushState(null, "", "/");
    draw();
};

// ---------------------------------------------------------------------
// Drawing. Everything here is the dock's own words, or an app's cut short and set as text.

const el = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string> = {}, ...kids: (Node | string)[]) => {
    const made = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) made.setAttribute(name, value);
    made.append(...kids);
    return made;
};

/** The icons the apps' own pages told the dock (desk.ts `isIcon`), kept for the next visit. */
const icons = readIcons(localStorage.getItem(ICONS_KEY));

/**
 * EACH PICTURE IS FETCHED ONCE for as long as the dock's page lives. The dock is drawn again and again (the store's
 * answer, a title, a width), each time with new elements, and the node says of a listing's picture "ask me each
 * time": an element made after the page has loaded asks the node again for the picture it is already showing,
 * eight at once on the dock's own connections. So the first element that has loaded a picture leaves it here as
 * drawn (the node gives a listing's picture to a picture element only, so it cannot be fetched as bytes), and
 * every later element shows that. Drawn at PICTURE_PX, well above any size the dock shows a mark at.
 */
const PICTURE_PX = 256;
const pictures = new Map<string, string>();
const keepPicture = (src: string, image: HTMLImageElement) => {
    if (pictures.has(src)) return;
    try {
        const canvas = document.createElement("canvas");
        const wide = image.naturalWidth, high = image.naturalHeight;
        canvas.width = PICTURE_PX;
        canvas.height = wide > 0 && high > 0 ? Math.max(1, Math.round((PICTURE_PX * high) / wide)) : PICTURE_PX;
        const pen = canvas.getContext("2d");
        if (!pen) return;
        pen.drawImage(image, 0, 0, canvas.width, canvas.height);
        pictures.set(src, canvas.toDataURL("image/png"));
    } catch {
        // Not kept: the next element asks the node, as before.
    }
};

/** An app's own icon where its page told one; otherwise the first letter of its name on a colour made from its account. */
const mark = (name: string, label: string, cls = "mark") => {
    // (The listing's own picture, where the app has one in the store; else what its page told the dock.)
    const icon = cls.startsWith("mark") ? (appOf(name) as App | undefined)?.icon ?? icons[name] : undefined;
    const letter = () => {
        let hue = 0;
        for (const c of name) hue = (hue * 31 + c.charCodeAt(0)) % 360;
        const made = el("span", { class: cls, "aria-hidden": "true" }, label.charAt(0).toUpperCase());
        made.style.setProperty("--h", String(hue));
        return made;
    };
    if (icon) {
        const image = el("img", { class: `${cls} icon`, alt: "", "aria-hidden": "true" });
        // (A picture that does not come is not left as a broken box: the letter stands in.)
        image.addEventListener("error", () => image.replaceWith(letter()), { once: true });
        const had = pictures.get(icon);
        if (!had && !icon.startsWith("data:")) image.addEventListener("load", () => keepPicture(icon, image), { once: true });
        image.src = had ?? icon;
        return image;
    }
    return letter();
};

/** An account's name as the dock says it, everywhere it says one: the mark in front, whole. ONE FUNCTION. */
const acct = (name: string) => el("span", { class: "acct" }, `@${name}`);

const draw = () => {
    const width = widthClass(window.innerWidth);
    document.body.dataset.width = width;
    document.body.dataset.signed = who ? "in" : "out";
    document.body.dataset.view = active ? "app" : "desktop";
    document.body.dataset.device = who && apart !== undefined ? "apart" : "";
    pwa.seen({ who, active, network: networkLabel() });
    drawTop();
    drawPanels();

    for (const [app, frame] of frames) frame.classList.toggle("on", app === active);
    tellShown();
    // (An app waits for the store's answer on a visit after the first, `show`: the stage is the dock's plain ground for
    // that moment, not the landing page. If the store does not answer at the first asking, the landing page says so.)
    $("desktop").hidden = !!active || !who || apart !== undefined || (!!pending && appsRead && !dockRead && dockTries === 0);
    $("tiles").hidden = !!stray;
    $("welcome").hidden = !!who;
    // (Signed out at an app's address: where the person was going, as text. Signing in comes back to this address,
    // which is then read again by the same rules, `parse`.)
    const going = who ? undefined : parse(location.pathname, location.search, location.hash);
    $("welcome-to").hidden = !going;
    $("welcome-to").textContent = going ? signInFirst(going) : "";
    drawCarried();

    const known = active ? appOf(active) : undefined;
    const title = active ? titles.get(active) : undefined;
    document.title = active ? `${known?.name ?? active}${title ? `: ${title}` : ""}` : "Home";
    // What is on top of an app belongs to that app's place on the stage: shown only while it is in front.
    $("ask").hidden = !asking || asking.askerApp !== active;
    drawBar();
    $("bar").hidden = wanted ? wanted.app !== active : !refused || refused.askerApp !== active;

    // An app whose page did not come up in its frame: said by the dock, over its place.
    const note = $("note");
    const mute = active !== undefined && silent.has(active);
    note.hidden = !mute;
    // THIS DEVICE'S SUPERVISOR IS NOT ENTERED AS THE DOCK'S ACCOUNT: said over the whole stage, whichever app or
    // none is in front, with the press that makes it so. Nothing else is offered there meanwhile.
    if (who && apart !== undefined) {
        const words = partedNote(who, apart);
        note.hidden = false;
        note.replaceChildren(
            el("p", {}, words.said),
            el("p", { class: "hint" }, words.hint),
            el("div", { class: "row" }, ...words.presses.map((press, i) => el("button", { class: `press${i ? " quiet" : ""}`, "data-continue": press.account }, press.label)), el("button", { class: "press quiet", "data-do": "sign-out" }, "Sign out")),
        );
        return;
    }
    // THE APP'S PAGE DID NOT COME UP HERE: said in words, with the one thing that works. There is no button for a
    // round: none exists any more, and one that led back to the same thing never helped. Where this browser does
    // not say which page asks (desk.ts `whyNotShown`), that is said, because the person can change it.
    if (mute && active) {
        const name = known?.name ?? active;
        const why = whyNotShown({ saidWhoAsked: $<HTMLIFrameElement>("opener").contentWindow?.saidWhoAsked });
        note.replaceChildren(
            el("p", {}, why === "no-referer" ? `Your browser is set not to tell sites where a request comes from, so ${name} cannot open here.` : `${name} cannot open inside this page.`),
            el("a", { class: "press", href: `${originOf(active, here)}${desk.routes[active] ?? "/"}`, target: "_blank", rel: "noopener" }, `Open ${name} in its own tab`),
        );
    }
};

/**
 * THE DOCK'S LINE OVER THE STORE'S PAGE while a place is kept (`carried`): which app, that nothing of it has been
 * loaded, and WHERE IT WOULD OPEN, as text (arrive.ts `carriedWords`). Under the bar, the dock's own; the stage is
 * moved down by its height, so that nothing of the store's page is under it. The deciding is in the store's page
 * (its own "Add"); "Not now" lets the place go and leaves the person in the store.
 */
const drawCarried = () => {
    const line = $("carried");
    const on = !!who && !!carried && active === STORE_APP && apart === undefined;
    line.hidden = !on;
    document.body.toggleAttribute("data-carried", on);
    if (!on || !carried) return void line.replaceChildren();
    const words = carriedWords({
        app: carried.app,
        path: carried.path,
        name: storeKnown.get(carried.app)?.name ?? "",
        ...(carried.asker ? { asker: { app: carried.asker, name: appOf(carried.asker)?.name ?? "" } } : {}),
        ...(carried.how ? { how: carried.how } : {}),
        ...(carried.cut ? { cut: carried.cut } : {}),
    });
    const key = JSON.stringify(words);
    if (line.dataset.said !== key) {
        line.dataset.said = key;
        line.replaceChildren(el("p", { class: "grow" }, el("b", {}, words.said), " ", words.then, " ", el("code", { id: "carried-where" }, words.where), words.after), el("button", { class: "press quiet", type: "button", "data-do": "carried-no" }, words.no));
    }
    document.body.style.setProperty("--carried-h", `${line.offsetHeight}px`);
};

// ---------------------------------------------------------------------
// THE LANDING PAGE: the dock's own page, not a frame. What the stage shows
// when no app is in front, and where the welcome ends. The network's name
// as the bar says it, a search field over the apps, and the apps THIS
// NETWORK HAS (`apps`: the dock's list, held to what is installed), each
// with its icon, its name, the one line the list says of it (left out
// where the list says none) and Open. Nothing is said of an app that the
// list does not say.

/** What is typed in the search field. */
let sought = "";
const matches = (app: App, text: string) => !text || [app.name, app.about, app.app].some((part) => part.toLowerCase().includes(text));

// ---------------------------------------------------------------------
// THE STORE (README, decision 36). On a network that has the app store the
// landing page is two things: THE ACCOUNT'S OWN APPS (its dock, as the
// store has it on chain), each with Open; and under them THE STORE'S
// LIST to find more in: the featured apps, the store's categories, and the
// apps whose name starts with what is typed, each with its picture, its
// name, its one line and Add (or Open, for one the account has). An app's
// name there opens ITS PAGE IN THE STORE (the store's own page, in a frame
// like any app's), where its description, pictures and Remove are.
//
// EVERYTHING IS ASKED OF THE STORE'S OWN CLIENT PLUGIN, on a channel the
// dock opens as that app's view (`carry.ask`, decision 17): the dock holds
// no token, asks no app's host as the account, and shows only what the
// store itself answers. Add is the store's own action, sent by its plugin
// as the account; the dock draws no question of its own about it.

/** The store's categories (asked once), the one chosen ("": all), the featured apps, and the list as last answered. */
let categories: string[] = [];
let category = "";
let featured: StoreCard[] = [];
let listed: StoreCard[] | undefined;
let listedMore = false;
/** Why the store's list could not be read, in the dock's words; "" when it was. */
let storeSaid = "";
/** The app being added now (its button says so and takes no second press). */
let adding: string | undefined;
/** Only the newest question's answer is shown. */
let listAsk = 0;
let listSoon: ReturnType<typeof setTimeout> | undefined;

const noteCards = (cards: readonly StoreCard[]) => {
    for (const card of cards) {
        const named = namedOf(card);
        if (named) storeKnown.set(named.app, named);
    }
};

/**
 * NOTHING OF AN APP THAT LEFT THE ACCOUNT'S LIST STAYS LOADED (the list was just read again: `readDock`). The person
 * removed it in the store (here, or on another device), or the dock had framed it from this device's stale copy of
 * the list before the store answered. Its frame is taken away at once (the page stops; its channels to the supervisor
 * are closed: `forget`), with what was on top of it or opened for it (an approval page it asked for or was asked
 * for, a window of another network), and the desk keeps nothing of it. IF IT WAS IN FRONT the person is where an
 * address naming it would bring them now: through `show`, so the store's page of it (or the dock's plain line).
 */
const dropGone = () => {
    const front = active && !mayShow(active) ? { app: active, path: desk.routes[active] } : undefined;
    const gone = leftTheList(desk, frames.keys(), mayShow);
    if (!gone.length && !front) return;
    if (asking && (!mayShow(asking.app) || !mayShow(asking.askerApp))) endAsking(true);
    if ((wanted && !mayShow(wanted.app)) || (outside && !mayShow(outside.app))) closeOutside();
    for (const app of gone) {
        const frame = frames.get(app);
        if (frame) {
            forget(frame);
            frame.remove();
            frames.delete(app);
        }
        titles.delete(app);
        heights.delete(app);
        greeted.delete(app);
        silent.delete(app);
    }
    save();
    if (front) {
        active = undefined;
        show(front.app, front.path, false, undefined, "removed");
    }
};

/** The account's own apps, asked of the store. False: the store did not answer. */
const readDock = async (): Promise<boolean> => {
    const as = who;
    if (!as || !carry) return false;
    try {
        // (The block this reading is no older than: the latest one this page had seen WHEN IT ASKED. fresh.ts)
        // The list is asked ONCE: so that there is such a block, the asking waits for the answer about the settings'
        // file, which the dock asks of the node itself as it starts and which says the node's block (the supervisor,
        // through which the list is asked, is not up before that). No answer: asked all the same, and the copy
        // is remembered without a block, which vouches for nothing.
        await blockKnown;
        if (who !== as) return false;
        const floor = seenNow;
        const cards = cardsOf(await carry.ask(STORE_APP, "my_apps"));
        if (who !== as) return false;
        noteCards(cards);
        apps = dockOf(cards, CANDIDATES);
        dockRead = true;
        dropGone();
        // (The app an approval was refused for is installed now, or the app that asked is gone: nothing to say.)
        if (refused && (mayShow(refused.app) || !mayShow(refused.askerApp))) refused = undefined;
        // (An app that is gone from the dock with a grant's entry still in the settings is remembered as taken out,
        // and a frame of it made with the camera and microphone is made again without.)
        noteRemoved();
        narrowFrames();
        // (The account's apps are known: the dock is present for those that may reach it while closed.)
        peer.sync();
        try {
            localStorage.setItem(DOCK_KEY, keepDock(localStorage.getItem(DOCK_KEY), as, apps));
        } catch {
            // Not kept.
        }
        // (The copy is remembered with that block.)
        fresh = withList(fresh, floor);
        keepFreshNow();
        drawDesktop();
        draw();
        // THE APP A PLACE WAS KEPT FOR IS NOW IN THE ACCOUNT'S LIST (the person added it in the store's page): the
        // dock goes on to where they were going. Its own record against the chain's list; nothing a page said.
        const on = carried;
        if (mayGoOn(on, { who, active, inDock })) {
            carried = undefined;
            show(on.app, on.path, true);
        }
        return true;
    } catch (e) {
        console.warn("home: the app store did not say which apps are yours:", e instanceof Error ? e.message : e);
        return false;
    }
};
/**
 * The same, asked until the store answers: it is loaded with the first question, and nothing else says which apps
 * are the account's, so the dock keeps asking (less and less often) and meanwhile says that it is waiting.
 */
let dockTries = 0;
const readDockSoon = (then: () => void) => {
    const as = who;
    void readDock().then((read) => {
        if (who !== as) return;
        if (read) {
            dockTries = 0;
            return then();
        }
        setTimeout(() => who === as && readDockSoon(then), Math.min(30_000, 1500 * 2 ** dockTries++));
        // (After the count: the landing page says it is waiting, also where an app waited with the stage plain.)
        drawDesktop();
        draw();
    });
};

/** The store's list for what is chosen and typed, and (once) its categories and featured apps. */
const readStore = () => {
    const as = who;
    if (!as || !carry) return;
    const mine = ++listAsk;
    const search = searchOf(sought);
    void carry.ask(STORE_APP, "apps", { category, search, page: { first: 24, after: null, last: null, before: null } }).then(
        (answer) => {
            if (who !== as || mine !== listAsk) return;
            const page = pageOf(answer);
            noteCards(page.cards);
            listed = page.cards;
            listedMore = page.next !== undefined;
            storeSaid = "";
            drawStore();
        },
        (e: unknown) => {
            if (who !== as || mine !== listAsk) return;
            storeSaid = "The App Store could not be read just now.";
            console.warn("home: the app store's list could not be read:", e instanceof Error ? e.message : e);
            drawStore();
        },
    );
    if (!categories.length) void carry.ask(STORE_APP, "categories").then((answer) => who === as && ((categories = categoriesOf(answer)), drawStore()), () => undefined);
    void carry.ask(STORE_APP, "featured").then((answer) => who === as && ((featured = cardsOf(answer)), noteCards(featured), drawStore()), () => undefined);
};

/** Add: the store's own action, as the account. Where the store's plugin cannot send it from here, the app's page in the store is shown, which can. */
const addApp = (app: string) => {
    const as = who;
    if (!as || !carry || adding || !isApp(app)) return;
    adding = app;
    drawStore();
    void carry
        .ask(STORE_APP, "add", { account: app })
        .then(
            () => readDock(),
            (e: unknown) => {
                console.warn("home: the app store did not add the app from here:", e instanceof Error ? e.message : e);
                if (who === as) show(STORE_APP, storePage(app), true);
            },
        )
        .finally(() => {
            adding = undefined;
            drawStore();
        });
};

const storeRow = (card: StoreCard) => {
    const mine = inDock(card.account);
    const name = card.name || card.account;
    return el(
        "div",
        { class: "app-row store-row", "data-store-app": card.account },
        // (The row's words are the way to the app's page in the store.)
        el(
            "a",
            { class: "store-about", href: address(STORE_APP, storePage(card.account)), "data-open": STORE_APP, "data-path": storePage(card.account), title: `${name} in the App Store` },
            mark(card.account, name),
            el("span", { class: "app-words" }, el("b", {}, name), ...(card.line ? [el("small", {}, card.line)] : [])),
        ),
        mine
            ? el("a", { class: "app-open", href: address(card.account, desk.routes[card.account] ?? "/"), "data-open": card.account, "aria-label": `Open ${name}` }, "Open")
            : el("button", { class: "app-open app-add", type: "button", "data-add": card.account, "aria-label": `Add ${name} to your apps`, ...(adding ? { disabled: "" } : {}) }, adding === card.account ? "Adding…" : "Add"),
    );
};

const drawStore = () => {
    const section = $("store");
    const on = !!who && !stray;
    section.hidden = !on;
    const nothing = drawNone();
    if (!on) return;
    const searching = !!searchOf(sought) || !!category;
    $("store-cats").replaceChildren(
        ...(categories.length
            ? [el("button", { class: `chip${category ? "" : " on"}`, type: "button", "data-cat": "", "aria-pressed": String(!category) }, "All"), ...categories.map((c) => el("button", { class: `chip${category === c ? " on" : ""}`, type: "button", "data-cat": c, "aria-pressed": String(category === c) }, categoryLabel(c)))]
            : []),
    );
    // (Featured: the network's own choice, shown first while nothing is being looked for. Then the list, without them.)
    const first = searching ? [] : featured;
    const rest = (listed ?? []).filter((card) => !first.some((f) => f.account === card.account));
    $("store-featured").replaceChildren(...first.map(storeRow));
    $("store-featured-head").hidden = !first.length;
    $("store-list").replaceChildren(...rest.map(storeRow));
    const said = $("store-said");
    said.textContent = storeSaid || (listed === undefined ? "…" : !rest.length && !first.length ? (nothing ? "" : searching ? "No app in the store matches." : "The store has no apps yet.") : listedMore ? "More apps are in the App Store." : "");
    said.hidden = !said.textContent;
};

const drawApps = () => {
    const text = sought.trim().toLowerCase();
    const found = apps.filter((app) => matches(app, text));
    $("tiles").replaceChildren(
        ...found.map((app) =>
            el(
                "a",
                { class: "app-row", href: address(app.app, desk.routes[app.app] ?? "/"), "data-open": app.app },
                mark(app.app, app.name),
                el("span", { class: "app-words" }, el("b", {}, app.name), ...(app.about ? [el("small", {}, app.about)] : [])),
                el("span", { class: "app-open", "aria-hidden": "true" }, "Open"),
            ),
        ),
    );
    $("mine-head").hidden = !found.length || !!stray;
    drawStore();
};

/** ONE SENTENCE WHEN NOTHING MATCHES what is looked for: none of the account's apps and, with the store below,
 *  nothing in the store's list as it is now (the list as last read until the store answers the search, then its
 *  answer). Whether it was said: the store's part then says nothing of its own. */
const drawNone = (): boolean => {
    const text = sought.trim().toLowerCase();
    const mine = apps.some((app) => matches(app, text));
    const stores = (listed ?? []).some((card) => [card.name, card.account].some((part) => part.toLowerCase().includes(text)));
    const say = !mine && !stores && !!text;
    const none = $("none");
    none.hidden = !say;
    none.textContent = say ? `No app matches "${sought.trim().slice(0, 40)}".` : "";
    return say;
};

const drawDesktop = () => {
    $("hello").textContent = who ? `Welcome to ${networkLabel()}` : "";
    $("lead").textContent = !who ? "" : apps.length ? "Pick somewhere to start." : dockRead ? "You have no apps yet. Add one from the App Store below." : dockTries ? "Waiting for the App Store to say which apps are yours…" : "";
    $("find-row").hidden = !who || !!stray;
    // AN ADDRESS THAT NAMES AN ACCOUNT THAT IS NOT ONE OF THE APPS HERE: said, with a link to a tab of its own. Its
    // site is not shown in this page and is told nothing.
    if (who && stray)
        $("lead").replaceChildren(
            el("span", { id: "stray" }, `"${stray.app}" is not one of the apps here. `),
            el("a", { id: "stray-open", href: `${originOf(stray.app, here)}${stray.path}`, target: "_blank", rel: "noopener noreferrer" }, `Open ${stray.app}.${NETWORK} in its own tab`),
        );
    drawApps();
};
$<HTMLInputElement>("find").addEventListener("input", (event) => {
    sought = (event.target as HTMLInputElement).value;
    drawApps();
    // (The store is asked once the typing rests.)
    clearTimeout(listSoon);
    listSoon = setTimeout(readStore, 250);
});

// ---------------------------------------------------------------------
// THE WELCOME of a new account (desk.ts `Welcome`): an itinerary of the
// dock's own. Only the dock can go from one app to the next, so the dock
// holds the list: Profile, Contacts, Favor, each at its own welcome page
// (`/welcome.html`, with who invited the account), and then the landing
// page. Each page asks its one question AS THE ACCOUNT, through its own
// plugin; the dock draws none of it and knows no answer.
//
// HOW A PAGE SAYS IT IS DONE: by asking the dock for Home, which is what a
// link to Home in any app's page is (`open-app` naming the dock itself).
// From the app the itinerary stands at, the dock goes on to the next step.
// From any other app it is what it says: the landing page. Nothing new was
// added to what a frame may say.
//
// IT ENDS when its last step is done, and also when the person goes
// anywhere by themselves (an app from the bar, Home, Back): it is an
// offer, and nobody is led back into it.
//
// WHERE THE INVITER COMES FROM: the dock's address names the inviter AND
// THE INVITE, `/?welcome=<inviter>&invite=<id>` (desk.ts `welcomeAsked`;
// the invite's accept page sends the new account there), and the invite's
// record on the chain is read before anything is said (invited.ts): it was
// used, it made this account, and that inviter paid for it. An address
// that does not check out starts nothing: the landing page. Each page of
// the itinerary is given both and checks the same record for itself.

/**
 * THE DOCK'S ADDRESS FOR A WELCOME PAGE IS THE APP'S ALONE (`/@profiles/`), never the page's own path. The node
 * answers an address of the dock's that ends like a file (`/@profiles/welcome.html`) with "not found" (only paths
 * without an ending fall back to the dock's page), so such an address would break on a reload. The itinerary says
 * which page it is: while a welcome stands at an app, that app's address shows its step (`show`).
 */
const placeOf = (app: string, route: string) => address(app, isWelcomeRoute(route) ? "/" : route);

/** An app's welcome page is taken away: the app opens at its first page the next time, loaded anew. */
const dropWelcomePage = (app: string) => {
    if (!isWelcomeRoute(desk.routes[app])) return;
    const frame = frames.get(app);
    if (frame) {
        forget(frame);
        frame.remove();
        frames.delete(app);
    }
    titles.delete(app);
    heights.delete(app);
    greeted.delete(app);
    closed(desk, app);
};

/** The itinerary is over (done, or left): nothing of it is kept, and no app stays at its welcome page. */
const endWelcome = () => {
    if (!desk.welcome) return;
    delete desk.welcome;
    for (const app of Object.keys(desk.routes)) if (app !== active) dropWelcomePage(app);
    save();
};

/** The step the itinerary stands at, of the apps this network has. */
const welcomeStep = () => (desk.welcome ? welcomeSteps(desk.welcome.inviter, apps.map((a) => a.app), desk.welcome.invite)[desk.welcome.at] : undefined);

/** Shows the step the itinerary stands at; after the last, the landing page. */
const stepWelcome = () => {
    if (!who || !desk.welcome) return;
    const step = welcomeStep();
    if (step) return show(step.app, step.path, true);
    endWelcome();
    drawDesktop();
    showDesktop(true);
};

/** The app in front asked for Home: the next step if the itinerary stands at that app, else the landing page. */
const homeAsked = (app: string) => {
    if (desk.welcome && welcomeStep()?.app === app) {
        desk.welcome.at++;
        active = undefined;
        dropWelcomePage(app);
        save();
        return stepWelcome();
    }
    active = undefined;
    dropWelcomePage(app);
    save();
    drawDesktop();
    showDesktop(true);
};

// ---------------------------------------------------------------------
// THE BAR, and what it opens.
//
// LEFT: the network's button (its name; on a phone its icon alone), then
// the app that is open. On a phone the open app is centred on the screen.
// RIGHT: the account's button: its picture, its name, and its fuel as a
// thin line under the name (under the picture on a phone).
//
// THE NETWORK'S PANEL: the account's favourite apps, then Home and "All
// apps", then "About this network". THE ACCOUNT'S PANEL: who it is; its
// fuel, as ONE link to the Resources app; its balance of the system token
// and of no other; the other accounts of this device; "Another account";
// Profile, Account & keys, Settings, Sign out.
//
// THE FIGURES (fuel, balance) are the account's own. The dock asks the app
// that owns each, through the one supervisor (carry.ts `ask`), and shows
// what that app's client plugin answers: no amount is worked out here
// except the one percentage (desk.ts `fuelPercent`).

/** The app whose plugin says the account's fuel, and where "get resources" is (the Supervisor's `FUEL_APP`). */
const FUEL_APP = "vserver";
/**
 * "GET RESOURCES" IN THE RESOURCES APP (packages/system/VirtualServer/ui, `components/get.tsx`): the first section of
 * its one page, named by the fragment (the app's host has no routes: a path would answer 404). The dock's address
 * is `/@vserver/#get`; a page that is open already is told the route and brings the section into view.
 */
const GET_RESOURCES = "/#get";
/** The app whose plugin says a balance (the Supervisor's `WALLET_APP`). */
const WALLET_APP = "tokens";
const PROFILE_APP = "profiles";
const INVITE_APP = "invite";

/** The account's fuel, in whole percent of its capacity; "none": this network does not bill; undefined: not known (yet). */
let fuel: { percent: number } | "none" | undefined;
/** The account's balance of the system token, as the wallet's plugin writes it, with the token's own name ("40.0000 PSI"). */
let money: string | undefined;
/** The system token: the one the network bills in, as the resource service says. 0: not known. */
let sysToken = 0;
let listening = false;

const readFuel = async () => {
    const as = who;
    if (!carry || !as || apart !== undefined || !isListed(FUEL_APP)) return;
    try {
        // (`fuel()`: the account's own tank. `balance` and `capacity` are whole numbers of the billing token's smallest unit.)
        const answer = (await carry.ask(FUEL_APP, "fuel")) as { enabled?: unknown; token?: unknown; balance?: unknown; capacity?: unknown } | null;
        if (who !== as) return;
        if (!answer || answer.enabled !== true) fuel = "none";
        else {
            const percent = fuelPercent(answer.balance, answer.capacity);
            fuel = percent === undefined ? undefined : { percent };
            if (typeof answer.token === "number" && Number.isInteger(answer.token) && answer.token > 0) sysToken = answer.token;
        }
    } catch (e) {
        // Not known: what was shown stays, and nothing is made up. (Said where somebody looking can read it.)
        console.debug(`dock: the fuel of ${as} was not read: ${(e as Error)?.message ?? e}`);
    }
};

const readMoney = async () => {
    const as = who;
    if (!carry || !as || apart !== undefined || !sysToken || !isListed(WALLET_APP)) return;
    try {
        type Token = { id?: unknown; precision?: unknown; label?: unknown };
        const [token, held] = (await Promise.all([carry.ask(WALLET_APP, "token", { id: sysToken }), carry.ask(WALLET_APP, "balances", { page: { first: 50 } })])) as [
            Token | null,
            { edges?: { node?: { token?: Token; amount?: unknown } }[]; page_info?: { has_next_page?: unknown } } | null,
        ];
        if (who !== as) return;
        const line = held?.edges?.find((edge) => edge.node?.token?.id === sysToken)?.node;
        const of = line?.token ?? token;
        const label = typeof of?.label === "string" ? of.label : "";
        // THE AMOUNT AS THE WALLET WRITES IT, with the token's own decimals. No line among the account's balances: it
        // holds none, written as zero with those decimals; unless the list goes on, when it is not known and not said.
        const zero = typeof of?.precision === "number" && of.precision >= 0 && of.precision <= 18 && held?.page_info?.has_next_page !== true ? (of.precision ? `0.${"0".repeat(of.precision)}` : "0") : undefined;
        const amount = typeof line?.amount === "string" ? line.amount : zero;
        money = amount === undefined || !label ? undefined : `${amount} ${label}`.slice(0, 48);
    } catch (e) {
        // Not known.
        console.debug(`dock: the balance of ${as} was not read: ${(e as Error)?.message ?? e}`);
    }
};

/** Both, and the bar is drawn with what came. */
const readFigures = async () => {
    await readFuel();
    drawTop();
    drawPanels();
    await readMoney();
    drawPanels();
    // A FIGURE THAT WAS NOT READ IS ASKED FOR AGAIN, a few times, a little later each: after a switch of account the
    // first read can come before the supervisor's host has the account's new sign-in (Supervisor host/remote.ts,
    // "A TOKEN GIVEN UP ELSEWHERE"), and nothing else would ask again until something changed on the chain.
    const as = who;
    if (!as || apart !== undefined || !carry || (fuel !== undefined && (money !== undefined || fuel === "none" || !sysToken))) return void (figureTries = 0);
    if (figureAgain !== undefined || figureTries >= 4) return;
    figureAgain = setTimeout(() => {
        figureAgain = undefined;
        if (who === as) void readFigures();
    }, 2500 * 2 ** figureTries++);
};
let figureTries = 0;
let figureAgain: ReturnType<typeof setTimeout> | undefined;
let soon = 0;
const readSoon = () => {
    clearTimeout(soon);
    soon = window.setTimeout(() => void readFigures(), 600);
};

const hereNow = () => `${location.pathname}${location.search}${location.hash}`;
const networkLabel = () => networkLabelOf(brand.name, networkName, NETWORK);
// (The network's profile was read, or is another: the bar, the landing page and what pwa.ts says are drawn again.)
brand.onChange(() => {
    drawDesktop();
    draw();
});

/** The fuel as a line: under the account's name, under its picture, and across its section of the panel. */
const fuelLine = () => {
    if (!fuel || fuel === "none") return undefined;
    const filled = el("i");
    filled.style.width = `${fuel.percent}%`;
    return el("span", { class: `fuel${fuel.percent < 10 ? " low" : ""}`, title: `Fuel: ${fuel.percent}%` }, filled);
};
const only = <T>(...nodes: (T | undefined | false)[]) => nodes.filter((n): n is T => !!n);

const drawTop = () => {
    const net = networkLabel();
    const netButton = $("net");
    // (The network's own logo where it has one; else a letter, as for an app with no picture.)
    const logo = brand.logo ? el("img", { class: "mark net icon", id: "net-logo", alt: "", "aria-hidden": "true", src: brand.logo }) : mark(`network ${NETWORK}`, net, "mark net");
    netButton.replaceChildren(logo, el("b", {}, net), el("span", { class: "caret", "aria-hidden": "true" }, "▾"));
    netButton.setAttribute("aria-label", who ? `${net}: your apps` : net);
    netButton.setAttribute("aria-expanded", String(panel === "net"));
    (netButton as HTMLButtonElement).disabled = !who;

    // WHICH APP IS OPEN: the dock's own word (its list's name for the app in front), and nothing the app said.
    const known = active ? appOf(active) : undefined;
    $("here").replaceChildren(...(active ? [mark(active, known?.name ?? active), el("b", {}, known?.name ?? active)] : [el("span", { class: "mark plain", "aria-hidden": "true" }, "⌂"), el("b", {}, "Home")]));

    // SOMEBODY IS TRYING TO REACH THE ACCOUNT in an app whose page is not open: how many, said here. The dock's own
    // word (who asked, for which app); nothing an app said and nothing of what was sent.
    const waiting = who ? peer.held() : [];
    const intro = $("intro");
    intro.hidden = waiting.length === 0;
    intro.setAttribute("aria-expanded", String(panel === "intro"));
    if (waiting.length) {
        const count = waiting.reduce((sum, h) => sum + h.count, 0);
        intro.setAttribute("aria-label", `Waiting for you: ${waiting.map((h) => `${h.from} in ${appOf(h.app)?.name ?? h.app}`).join(", ")}`);
        intro.replaceChildren(el("span", { class: "dot", "aria-hidden": "true" }), el("b", {}, String(count)));
    }

    const me = $("me");
    me.setAttribute("aria-expanded", String(panel === "me"));
    if (!who) {
        me.replaceChildren(el("b", {}, "Sign in"));
        me.setAttribute("aria-label", "Sign in");
        me.title = "";
        return;
    }
    me.setAttribute("aria-label", `Your account: ${who}${fuel && fuel !== "none" ? `, fuel ${fuel.percent}%` : ""}`);
    me.title = `Signed in as ${who}`;
    me.replaceChildren(
        mark(who, who, "avatar"),
        el("span", { class: "who" }, acct(who), ...only(fuelLine())),
        el("span", { class: "ava" }, mark(who, who, "avatar"), ...only(fuelLine())),
        el("span", { class: "caret", "aria-hidden": "true" }, "▾"),
    );
};

type Panel = "net" | "me" | "intro";
/** What the bar has open, and which of its views. */
let panel: Panel | undefined;
let view: "main" | "all" | "about" | "settings" | "connections" = "main";
/** What a "Test" of one of the person's own servers found (by its address), while this page lives. */
const relayTests = new Map<string, TestVerdict | "testing">();
let forgot = false;

const openPanel = (which: Panel, of: typeof view = "main") => {
    if (!who) return;
    const moved = panel !== which || view !== of;
    panel = which;
    view = of;
    forgot = false;
    document.body.dataset.panel = which;
    drawTop();
    drawPanels();
    // (The account's figures as they are now, each time its panel is opened.)
    if (which === "me" && of === "main") void readFigures();
    // The keyboard goes where the eye went. NOT AWAY FROM WHERE THE PERSON ALREADY PUT IT: a field of the panel
    // that has the keyboard by then keeps it (a key meant for that field landed on the panel's first button, "Back",
    // and the Connections screen was left with what was typed: seen in the walks as a relay that was never added).
    if (moved)
        window.setTimeout(() => {
            const shown = $(`panel-${which}`);
            if (!shown.contains(document.activeElement)) shown.querySelector<HTMLElement>("button, a")?.focus({ preventScroll: true });
        }, 30);
};

const closePanel = () => {
    if (!panel) return;
    const was = panel;
    const within = $(`panel-${was}`).contains(document.activeElement);
    panel = undefined;
    view = "main";
    delete document.body.dataset.panel;
    drawTop();
    drawPanels();
    if (within) $(was).focus({ preventScroll: true });
};

const appRow = (app: App, attrs: Record<string, string> = {}) =>
    el("button", { class: `item${app.app === active ? " on" : ""}`, type: "button", "data-open": app.app, title: app.about, ...attrs }, mark(app.app, app.name), el("span", { class: "name" }, app.name));

const netPanel = (): (Node | string)[] => {
    const net = networkLabel();
    const installed = apps.map((a) => a.app);
    if (view === "all")
        return [
            el("div", { class: "head" }, el("span", {}, "All apps"), el("button", { class: "link", type: "button", "data-do": "net-main" }, "Done")),
            ...apps.map((app) => {
                const starred = isFavourite(desk, app.app);
                return el(
                    "div",
                    { class: "starred" },
                    appRow(app),
                    el("button", { class: "star", type: "button", "data-star": app.app, "aria-pressed": String(starred), "aria-label": starred ? `${app.name}: take out of your favourites` : `${app.name}: add to your favourites`, title: starred ? "A favourite" : "Add to favourites" }, starred ? "★" : "☆"),
                );
            }),
            ...(apps.length ? [] : [el("p", { class: "said" }, appsRead ? "You have no apps yet." : "…")]),
            // (These are the account's own apps. More are in the store: its own page, like any app's.)
            ...([el("div", { class: "rule" }), el("button", { class: `item${active === STORE_APP ? " on" : ""}`, type: "button", id: "net-store", "data-do": "net-store", title: "Find apps and add them" }, el("span", { class: "mark plain", "aria-hidden": "true" }, "＋"), el("span", { class: "name" }, "Get more apps"))]),
        ];
    if (view === "about")
        return [
            el("div", { class: "head" }, el("span", {}, "About this network"), el("button", { class: "link", type: "button", "data-do": "net-main" }, "Back")),
            el("p", { class: "said" }, el("b", {}, net), el("br"), `${NETWORK} · ${apps.length} ${apps.length === 1 ? "app" : "apps"}`),
            el("p", { class: "said" }, "Your apps open here, under this bar. You sign in once, for all of them. Each app runs on its own and cannot see the others."),
        ];
    const favourites = favouritesOf(desk, installed)
        .map((name) => apps.find((a) => a.app === name))
        .filter((a): a is App => !!a);
    const home = (cls: string, label: Node[]) => el("button", { class: `${cls}${active ? "" : " on"}`, type: "button", "data-do": "desktop", title: "All your apps" }, ...label);
    return [
        // (In a tab of a browser, on a narrow window: "Improve your experience", the first row. And "Update", only while a new build of the dock is ready. pwa.ts.)
        ...pwa.rows("net"),
        el("div", { class: "head" }, el("span", {}, document.body.dataset.width === "narrow" ? `${net} · favourites` : "Favourites"), el("button", { class: "link", type: "button", "data-do": "net-all" }, document.body.dataset.width === "narrow" ? "All apps" : "Edit")),
        // (Wide: a list. The same apps as a grid on a phone, with Home first; one of the two is shown.)
        el(
            "div",
            { class: "rows" },
            ...favourites.map((app) => appRow(app)),
            ...(favourites.length ? [] : [el("p", { class: "said" }, appsRead ? "No favourites yet. Press Edit and star the apps you use." : "…")]),
            el("div", { class: "rule" }),
            home("item", [el("span", { class: "mark plain", "aria-hidden": "true" }, "⌂"), el("span", { class: "name" }, "Home")]),
            el("button", { class: "item", type: "button", "data-do": "net-all" }, el("span", { class: "mark plain", "aria-hidden": "true" }, "⋯"), el("span", { class: "name" }, "All apps")),
        ),
        el(
            "div",
            { class: "grid" },
            home("cell", [el("span", { class: "mark plain", "aria-hidden": "true" }, "⌂"), el("span", {}, "Home")]),
            ...favourites.map((app) => el("button", { class: `cell${app.app === active ? " on" : ""}`, type: "button", "data-open": app.app, title: app.about }, mark(app.app, app.name), el("span", {}, app.name))),
        ),
        el("div", { class: "rule" }),
        el("button", { class: "item dim", type: "button", "data-do": "net-about" }, "About this network"),
    ];
};

// ---------------------------------------------------------------------
// THE ACCOUNT'S SETTINGS, and how things look (README, decision 24).
//
// What the account chose here is kept as an app's settings are (common-lib `settings.ts`: one document, a copy on the
// device for the first picture, a sealed file of the user's own as the truth once the platform can write one; until
// then the device's copy is all there is, and the Settings panel says so). THE APPEARANCE is also the first of THE
// USER'S PREFERENCES, which every page of the network honours: the dock says it to every page (`keepPreferences`: a
// cookie of the network's domain, read by each page before it draws; and to each page under the bar, a word).

let settings: Settings<HomeSettings> | undefined;
/** The settings file's name in the dock's folder of the account's files (Home client-plugin `SETTINGS_FILE`; Supervisor host/user-preferences.ts). */
const SETTINGS_NAME = "preferences";
/** Whether the settings on this page are the account's file's (read, and nothing here unwritten). Until then: the device's copy. */
let synced = false;
/** No app's frame is made for an account before its settings file was first read (desk.ts `frameGate`). */
const settingsGate = frameGate();
/**
 * THE APPS THIS DEVICE SAW TAKEN OUT OF THE DOCK while they still had a grant's entry (desk.ts `removedNow`): put
 * back, they start with no grants. Kept on the device, by account.
 */
let removed: string[] = [];
/** Whether a grant can hold for `app` now: it is in the account's dock, and was not taken out of it since its entries were written. */
const hasGrants = (app: string) => inDock(app) && !removed.includes(app);
/**
 * THE SETTINGS AS EVERY USE OF A GRANT READS THEM (ring, reach, the camera and microphone): without the entries of
 * apps a grant cannot hold for now (desk.ts `grantsOf`). ENFORCED HERE, AT THE READ; what lingers in the file is
 * dropped with the person's next change. (The dock's list is known before any app's frame is made: `show` waits
 * for it, `appsRead`, as it waits for the settings.)
 */
const grants = (): HomeSettings | undefined => {
    const got = settings?.get();
    return got ? { ...got, ...grantsOf(got, hasGrants) } : undefined;
};
/** What is remembered of removals is brought up to date: when the store said the dock, and when the settings changed. */
const noteRemoved = () => {
    if (!who || !settings) return;
    const next = removedNow(removed, settings.get(), dockRead ? inDock : undefined);
    if (JSON.stringify(next) === JSON.stringify(removed)) return;
    const gone = next.filter((app) => !removed.includes(app));
    removed = next;
    try {
        localStorage.setItem(REMOVED_KEY, keepRemoved(localStorage.getItem(REMOVED_KEY), who, removed));
    } catch {
        // Not kept: this page still goes by it.
    }
    for (const app of gone) rings.revoked(app);
    if (gone.length) {
        narrowFrames();
        peer.sync();
    }
};
/**
 * A FRAME THAT WAS MADE WITH MORE THAN ITS APP MAY HAVE NOW (the camera and microphone, for an app the store has
 * since said is no longer in the dock: the frame was made from the device's copy of the dock's list) is taken
 * away, and made again where it was in front: what a frame is allowed cannot be changed on a frame that lives.
 */
function narrowFrames(): void {
    for (const [app, frame] of [...frames]) {
        const had = frame.getAttribute("allow") ?? "";
        if (had === frameAllow(grants(), app) || !had.includes("camera")) continue;
        forget(frame);
        frame.remove();
        frames.delete(app);
        if (active === app) show(app, desk.routes[app], false);
    }
}
let syncing = false;
/** What the Settings last said of an older copy of the file (settings.ts `older`). */
let olderSaid = false;
let syncedAt = 0;
const toHex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const fromHex = (text: string) => {
    // (A plugin's answer writes bytes as hex in capitals; the vault's in small letters.)
    const hex = text.toLowerCase();
    if (hex.length % 2 || /[^0-9a-f]/.test(hex)) throw new Error("not bytes");
    const out = new Uint8Array(hex.length / 2);
    for (let i = 0; i < out.length; ++i) out[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
    return out;
};
const carrying = (): Carrier => {
    if (!carry || apart !== undefined || device === undefined) throw new Error("the supervisor is not this account's yet");
    return carry;
};
/**
 * THE ACCOUNT'S FILE IS READ and this device's copy reconciled with it (common-lib settings.ts `load`). Called when
 * the supervisor's frame says it runs as the dock's account, and again when the person comes back to the page (the
 * vault may have been opened meanwhile; another device may have written). NEVER STOPS OR SAYS ANYTHING: a locked
 * vault, no file, no folder, no fuel: the device's copy stands and the next call tries again.
 */
const syncSettings = () => {
    const mine = settings;
    if (!mine || syncing || !carry || apart !== undefined || device === undefined) return;
    syncing = true;
    syncedAt = Date.now();
    // (The file's handle as this page knew it BEFORE the reading is asked for: fresh.ts `withSettings`.)
    const before = lastHandle;
    const as = who;
    void mine
        .load()
        .catch(() => false)
        .then((done) => {
            syncing = false;
            if (settings !== mine) return;
            // (The first read has settled, whichever way: the frames that waited for it are made now.)
            settingsGate.lift();
            // THE COPY IS THE FILE'S NOW (read, nothing here unwritten, and not an older file put back): it is
            // remembered under the file's handle, if that was the same before and after. Otherwise nothing is.
            if (done && !mine.unwritten && !mine.older) {
                void askHandle().then((after) => {
                    if (who !== as || settings !== mine || mine.unwritten) return;
                    fresh = withSettings(fresh, before, after);
                    keepFreshNow();
                });
            } else if (mine.older || mine.unwritten) {
                fresh = withoutSettings(fresh);
                keepFreshNow();
            }
            const now = done && !mine.unwritten;
            if (now !== synced || mine.older !== olderSaid) {
                synced = now;
                olderSaid = mine.older;
                drawPanels();
            }
        });
};
/** (Not more often than this when the person only comes back to the page.) */
const SYNC_EVERY_MS = 30_000;
const syncOnReturn = () => {
    if (document.visibilityState === "visible" && (!synced || Date.now() - syncedAt > SYNC_EVERY_MS)) syncSettings();
};
document.addEventListener("visibilitychange", syncOnReturn);
window.addEventListener("focus", syncOnReturn);

/** The account in front has these preferences: every page under the bar, and the dock's own asked pages, are told. */
const tellPreferences = () => {
    const said = { dock: 1, type: "preferences", preferences: preferences.current };
    for (const shown of pages.values()) shown.frame.contentWindow?.postMessage(said, originOf(shown.app, here));
};

/** The account changed (or nobody is signed in): its settings, and its preferences in front for every page. */
const takeSettings = () => {
    settings = undefined;
    settingsGate.reset();
    if (!who) return void keepPreferences(null);
    const as = who;
    const key = settingsKeyOf(who);
    /** A change could not be put in the account's file now: the panel says the settings are on this device (till a later try succeeds). */
    const notWritten = () => {
        if (settings !== mine || !synced) return;
        synced = false;
        drawPanels();
    };
    const mine = (settings = openSettings<HomeSettings>({
        account: who,
        app: DOCK_APP,
        name: "preferences",
        defaults: HOME_SETTINGS,
        clean: cleanSettings,
        // (The device's copy never holds the person's own servers, a relay's password among them: desk.ts `deviceCopy`.)
        cache: { read: () => localStorage.getItem(key), write: (text) => localStorage.setItem(key, deviceCopy(text)) },
        // THE VAULT'S TWO CALLS, through the one supervisor on the dock's own channel (carry.ts `seal`): the app is the
        // supervisor's word (the dock's origin), the account is this one, and no key comes here.
        seal: {
            seal: async (plain) => {
                try {
                    return fromHex(await carrying().seal("seal", SETTINGS_NAME, toHex(plain), as));
                } catch (e) {
                    // NOT SEALED (the vault is locked, or has no settings key until the passkey next opens it): as below.
                    notWritten();
                    throw e;
                }
            },
            open: async (sealed) => fromHex(await carrying().seal("unseal", SETTINGS_NAME, toHex(sealed), as)),
        },
        // THE FILE, `@<account>/apps/home/preferences` of the account's own files: the dock's client plugin asks the
        // Files app's for it (Home client-plugin). A write is one transaction from the account's fuel; nobody is asked.
        store: {
            read: async () => {
                const bytes = await carrying().ask(DOCK_APP, "settings_read");
                return typeof bytes === "string" ? fromHex(bytes) : null;
            },
            write: async (bytes) => {
                // (This device changes the file: its copy is no longer known to be the file the handle named.)
                if (who === as) {
                    fresh = withoutSettings(fresh);
                    lastHandle = undefined;
                    keepFreshNow();
                }
                try {
                    await carrying().ask(DOCK_APP, "settings_write", { bytes: toHex(bytes) });
                } catch (e) {
                    // NOT WRITTEN (the folder was ended in Files, no fuel, the node is away): the device's copy holds
                    // the change, the panel says where the settings are kept now, and nobody is asked anything.
                    notWritten();
                    throw e;
                }
                // (Written: what the panel says of where the settings are kept is right the next time it is drawn.)
                setTimeout(() => {
                    if (settings !== mine || synced === !mine.unwritten) return;
                    synced = !mine.unwritten;
                    drawPanels();
                }, 0);
            },
        },
    }));
    synced = false;
    syncedAt = 0;
    removed = keptRemoved(localStorage.getItem(REMOVED_KEY), as);
    // (The file said otherwise than this device had: taken as a choice made here is.)
    mine.subscribe((now) => {
        if (settings !== mine || who !== as) return;
        if (now.favourites !== undefined) desk.favs = now.favourites;
        keepPreferences(as, { appearance: now.appearance });
        tellPreferences();
        // (An app whose entries are gone from the settings need not be remembered as taken out any more.)
        noteRemoved();
        // (Which apps may reach the account while closed may have come from its file.)
        peer.sync();
        draw();
        drawDesktop();
    });
    // WHAT THE DESK KEPT BEFORE THERE WERE SETTINGS (the favourites, in `home.desk.v1`) is moved, once.
    if (mine.get().favourites === undefined && desk.favs !== undefined) mine.set({ favourites: desk.favs });
    const now = mine.get();
    if (now.favourites !== undefined) desk.favs = now.favourites;
    keepPreferences(who, { appearance: now.appearance });
};

/** The person chose how things look. */
const choose = (appearance: Appearance) => {
    if (!who || !settings) return;
    settings.set({ ...grantsNow().drop, appearance });
    keepPreferences(who, { appearance });
    tellPreferences();
    drawPanels();
    // (The choice that holds keeps the keyboard: the panel was drawn anew.)
    document.querySelector<HTMLElement>(`#panel-me [data-do="look-${appearance}"]`)?.focus();
};

const APPEARANCES: readonly (readonly [Appearance, string])[] = [["dark", "Dark"], ["auto", "Auto"], ["light", "Light"]];
const appearanceRow = () => {
    const now = settings?.get().appearance ?? "auto";
    return el(
        "div",
        { class: "choice", id: "me-appearance" },
        el("span", { id: "me-appearance-name" }, "Appearance"),
        el("div", { class: "seg", role: "radiogroup", "aria-labelledby": "me-appearance-name" }, ...APPEARANCES.map(([value, name]) => el("button", { type: "button", role: "radio", "aria-checked": String(value === now), "data-do": `look-${value}` }, name))),
        el("small", {}, now === "auto" ? "As this device is set, in every app" : `${now === "dark" ? "Dark" : "Light"}, in every app`),
    );
};

/** The person's own servers and choices, or the default: none, the host's first, not relay only. */
const relaysNow = () => settings?.get().relays ?? RELAYS_DEFAULT;
/**
 * A change of them is kept in the account's sealed file AT ONCE, not after the usual wait: the device's copy does
 * not hold them (desk.ts `deviceCopy`), so until the file is written the change is in this page's memory only.
 */
const setRelays = (relays: HomeSettings["relays"]) => {
    const mine = settings;
    if (!mine) return;
    mine.set({ relays });
    void mine.flush().catch(() => undefined);
};
const connectionsLine = () => {
    const now = relaysNow();
    const on = now.servers.filter((server) => server.on).length;
    const servers = on === 0 ? (now.servers.length ? "Your servers are switched off" : "No servers of your own") : on === 1 ? "1 server of your own" : `${on} servers of your own`;
    return now.relayOnly ? `${servers}. Relay only` : servers;
};
/**
 * "CONNECTIONS": THE SERVERS THAT HELP TWO DEVICES REACH EACH OTHER (relays.ts). The person's own list is empty until
 * they type one; nothing here contacts a server but the press on "Test".
 */
const connectionsPanel = (): (Node | string)[] => {
    const now = relaysNow();
    // (Not a password field: no password manager is to offer the account's passkey or a saved login here. Hidden as one by the style.)
    const field = (id: string, label: string, more: Record<string, string> = {}) =>
        el("input", { id, type: "text", "aria-label": label, placeholder: label, autocomplete: "off", autocapitalize: "none", autocorrect: "off", spellcheck: "false", "data-1p-ignore": "true", "data-lpignore": "true", ...more });
    return [
        el("div", { class: "head" }, el("span", {}, "Connections"), el("button", { class: "link", type: "button", "data-do": "me-settings" }, "Back")),
        el("p", { class: "said", id: "relay-what" }, "Calls and direct messages go straight between two devices. Where the devices cannot reach each other, a server helps: a STUN server tells a device its address, a TURN relay passes the sealed data on."),
        el("div", { class: "head" }, el("span", {}, "Your host")),
        el("p", { class: "said", id: "relay-host" }, "Your host offers no relay yet."),
        el("div", { class: "head" }, el("span", {}, "Your own servers")),
        ...(now.servers.length
            ? now.servers.map((server) => {
                  const test = relayTests.get(server.url);
                  const what = kindOf(server) === "stun" ? "STUN" : `Relay, as ${server.username}`;
                  const result = test === "testing" ? "Testing…" : test ? test.words : server.on ? "On" : "Off: used by nothing";
                  return el(
                      "div",
                      { class: "relay-row", "data-url": server.url },
                      el("button", { class: "item switch-row", type: "button", role: "switch", "aria-checked": String(server.on), "data-do": "relay-on", "data-url": server.url }, el("div", {}, el("span", { class: "relay-url" }, server.url), el("small", { class: test && test !== "testing" ? (test.ok ? "relay-ok" : test.ok === false ? "relay-bad" : "") : "" }, `${what}. ${result}`)), el("span", { class: `switch${server.on ? " on" : ""}`, "aria-hidden": "true" })),
                      el("div", { class: "relay-acts" }, el("button", { class: "link", type: "button", "data-do": "relay-test", "data-url": server.url, ...(test === "testing" ? { disabled: "" } : {}) }, "Test"), el("button", { class: "link", type: "button", "data-do": "relay-remove", "data-url": server.url, "aria-label": `Remove ${server.url}` }, "Remove")),
                  );
              })
            : [el("p", { class: "said", id: "relay-none" }, "None. Nothing is preset: add a server only if you or someone you trust runs one, or you have an account with one.")]),
        el(
            "form",
            { class: "relay-form", id: "relay-form", autocomplete: "off" },
            field("relay-url", "turn:relay.example.com:3478"),
            field("relay-user", "Username (for a relay)"),
            field("relay-pass", "Password (for a relay)", { class: "secret" }),
            el("p", { class: "relay-error", id: "relay-error", role: "alert" }),
            el("button", { class: "relay-add", type: "submit", "data-do": "relay-add" }, "Add server"),
        ),
        el("p", { class: "said", id: "relay-means" }, WHAT_IT_MEANS, " Adding a server sends it nothing; it is used when a call or a direct connection is made, and when you press Test."),
        ...(now.servers.length
            ? [
                  el(
                      "div",
                      { class: "choice", id: "relay-first" },
                      el("span", { id: "relay-first-name" }, "Try first"),
                      el("div", { class: "seg", role: "radiogroup", "aria-labelledby": "relay-first-name" }, el("button", { type: "button", role: "radio", "aria-checked": String(now.first === "host"), "data-do": "relay-first-host" }, "My host's relay"), el("button", { type: "button", role: "radio", "aria-checked": String(now.first === "own"), "data-do": "relay-first-own" }, "My own servers")),
                  ),
              ]
            : []),
        el("div", { class: "rule" }),
        el(
            "button",
            { class: "item switch-row", type: "button", role: "switch", "aria-checked": String(now.relayOnly), id: "relay-only", "data-do": "relay-only" },
            el("div", {}, "Relay only", el("small", {}, now.relayOnly ? "Your address is never shown to the other side. Where no relay answers, calls and direct connections are not made" : "Off: devices connect directly where they can, and each side then sees the other's address")),
            el("span", { class: `switch${now.relayOnly ? " on" : ""}`, "aria-hidden": "true" }),
        ),
        synced ? el("p", { class: "said", id: "relay-kept" }, "Kept in your files, sealed with your passkey: the same wherever you sign in.") : el("p", { class: "said", id: "relay-kept" }, "Not in your files yet: they could not be written now. Your servers are never kept on a device, so until then they last only while this page is open."),
    ];
};

const mePanel = (): (Node | string)[] => {
    if (!who) return [];
    if (view === "connections") return connectionsPanel();
    if (view === "settings")
        return [
            el("div", { class: "head" }, el("span", {}, "Settings"), el("button", { class: "link", type: "button", "data-do": "me-main" }, "Back")),
            // (Installing the network on this device, where it is not, shown as it is done here; "Reload" in the installed app: pwa.ts.)
            ...pwa.rows("settings"),
            appearanceRow(),
            el("div", { class: "rule" }),
            el("button", { class: "item", type: "button", "data-do": "net-all" }, el("div", {}, "Favourite apps", el("small", {}, "Which apps the network's button lists first"))),
            // (The web, the installed app, the desktop app: what each gives and whose word each takes. A document of its own: ways.ts.)
            el("a", { class: "item", id: "me-ways", href: "/ways.html" }, el("div", {}, `Ways to use ${networkLabel()}`, el("small", {}, "Web, installed, or the desktop app: what each gives"))),
            ...reachRows(),
            ...ringRows(),
            ...mediaRows(),
            el("div", { class: "rule" }),
            el("button", { class: "item", type: "button", id: "me-connections", "data-do": "me-connections" }, el("div", {}, "Connections", el("small", {}, connectionsLine()))),
            el("button", { class: "item", type: "button", "data-do": "forget-places" }, el("div", {}, forgot ? "Forgotten" : "Forget where each app was", el("small", {}, "Each app then opens at its first page"))),
            synced ? el("p", { class: "said", id: "me-kept" }, "Kept in your files, sealed with your passkey: the same wherever you sign in.") : el("p", { class: "said", id: "me-kept" }, "Kept on this device, for ", acct(who), " only."),
            // (common-lib settings.ts, `older`: a file older than one this device had seen was put back, and was refused.)
            ...(settings?.older ? [el("p", { class: "said", id: "me-older" }, "An older copy of your settings was found in your files and not used.")] : []),
        ];
    const rest = account.accounts.filter((name) => name !== who);
    const line = fuelLine();
    const resources = el("span", { class: "dim" }, "Get resources ›");
    const words = el("div", { class: "line" }, el("span", {}, "Fuel ", el("span", { class: "dim", id: "fuel-percent" }, fuel && fuel !== "none" ? `${fuel.percent}%` : "")), resources);
    return [
        el("div", { class: "item", id: "me-who" }, mark(who, who, "avatar big"), el("div", {}, el("b", {}, acct(who)), el("small", {}, "Signed in, for every app here"))),
        el("div", { class: "rule" }),
        // THE FUEL SECTION IS ONE LINK, to the Resources app. (A network that does not bill has no fuel: no section.)
        ...(fuel === "none" || !isListed(FUEL_APP) ? [] : [el("button", { class: "item fuel-row", type: "button", id: "me-fuel", "data-open": FUEL_APP, "data-path": GET_RESOURCES, title: "Opens Resources" }, words, ...only(line))]),
        // THE SYSTEM TOKEN, and no other: the amount and the token's own name, as the wallet says them.
        // (THE ROW STANDS FROM THE PANEL'S FIRST PICTURE, its amount filled in when it is read: a row that appeared
        // a moment after the panel opened moved every row under it down by one, under the pointer.)
        ...(isListed(WALLET_APP) ? [el("button", { class: "item", type: "button", id: "me-money", "data-open": WALLET_APP }, el("span", { class: "name" }, money ?? "\u00a0"), el("span", { class: "grow" }), el("span", { class: "dim" }, "Wallet ›"))] : []),
        ...(fuel === "none" && !isListed(WALLET_APP) ? [] : [el("div", { class: "rule" })]),
        ...(rest.length ? [el("div", { class: "head" }, el("span", {}, "Switch account"))] : []),
        ...rest.map((name) => el("button", { class: "item", type: "button", "data-switch": name }, mark(name, name, "avatar"), acct(name))),
        el("button", { class: "item dim", type: "button", "data-do": "switch" }, "＋ Another account"),
        // A NEW ACCOUNT is made by an invite, and the Invite app makes one: its first page. (A network without it: no row.)
        ...(isListed(INVITE_APP) ? [el("button", { class: "item dim", type: "button", id: "me-new-account", "data-open": INVITE_APP, "data-path": "/" }, "＋ Create a new account")] : []),
        el("div", { class: "rule" }),
        ...(isListed(PROFILE_APP) ? [el("button", { class: "item", type: "button", "data-open": PROFILE_APP }, "Profile")] : []),
        el("button", { class: "item", type: "button", "data-do": "manage" }, "Account & keys"),
        el("button", { class: "item", type: "button", "data-do": "me-settings" }, "Settings"),
        el("button", { class: "item", type: "button", "data-do": "sign-out" }, "Sign out"),
    ];
};

/** What waits for the account in apps that are not open: one row each, which opens the app. Who and which app; nothing else is known here. */
const introPanel = (): (Node | string)[] => [
    el("div", { class: "head" }, el("span", {}, "Waiting for you")),
    ...peer.held().map((h) =>
        el(
            "div",
            { class: "intro-row" },
            el("button", { class: "item", type: "button", "data-open": h.app }, mark(h.app, appOf(h.app)?.name ?? h.app), el("div", {}, appOf(h.app)?.name ?? h.app, el("small", {}, acct(h.from), ` is trying to reach you${h.count > 1 ? ` (${h.count})` : ""}`))),
            el("button", { class: "link", type: "button", "data-do": "intro-drop", "data-app": h.app, "aria-label": `Dismiss ${appOf(h.app)?.name ?? h.app}` }, "Dismiss"),
        ),
    ),
];

/**
 * AN APP AS A GRANT'S ROW NAMES IT: ITS ACCOUNT FIRST, then the name its listing gives it, in quotes (the publisher's
 * words, cut to plain ones). The row is where the person decides whom to trust: a listing called "Chat" by an
 * account that is not @chat must not read as Chat.
 */
const appSaid = (app: string): (Node | string)[] => {
    const name = appOf(app)?.name;
    return [acct(app), name ? ` (“${plainName(name)}”)` : ""];
};
/**
 * THE SWITCHES TAKE NO PRESS FOR A MOMENT after the Settings came up AT AN APP'S ASKING (`dock.settings()`): the app
 * in front chose the moment, and a press the person was already making for it must not land on the switch that
 * gives that app a grant. As for an approval page (`ASK_HOLD_MS`).
 */
const switchHold = pressHold(ASK_HOLD_MS);
const settingsAsked = () => {
    switchHold.start();
    openPanel("me", "settings");
    $("panel-me").classList.add("hold");
    window.setTimeout(() => void (switchHold.holds() || $("panel-me").classList.remove("hold")), ASK_HOLD_MS + 20);
};
/**
 * The account's settings as the person's next change writes them: WITHOUT THE GRANTS OF APPS THAT ARE NO LONGER IN
 * THE DOCK (desk.ts `grantsOf`), once the store has said which apps those are. `drop` goes into the same write.
 */
const grantsNow = () => {
    const got = settings!.get();
    if (!dockRead) return { now: got, drop: {} };
    const drop = grantsOf(got, hasGrants);
    // (THEIR ENTRIES GO WITH THIS WRITE, so nothing is left to remember them by: an app that was put back is, from
    // this change on, an app like any other, and the press that follows may give it a grant again.)
    if (removed.length) {
        removed = [];
        try {
            localStorage.setItem(REMOVED_KEY, keepRemoved(localStorage.getItem(REMOVED_KEY), who!, removed));
        } catch {
            // Not kept.
        }
    }
    return { now: { ...got, ...drop }, drop };
};

/** "MAY REACH ME WHEN CLOSED", for each app that could: those the account decided and those whose page asked to be present (no app is on by default). */
const reachRows = (): Node[] => {
    const now = grants();
    const named = [...new Set([...REACH_DEFAULT, ...Object.keys(now?.reach ?? {}), ...peer.seen()])].filter(inDock).sort();
    if (!named.length) return [];
    return [
        el("div", { class: "rule" }),
        el("div", { class: "head" }, el("span", {}, "May reach you when closed")),
        ...named.map((app) => {
            const on = mayReachClosed(now, app);
            return el("button", { class: "item switch-row", type: "button", role: "switch", "aria-checked": String(on), "data-do": "reach", "data-app": app }, mark(app, appOf(app)?.name ?? app), el("div", {}, ...appSaid(app), el("small", {}, on ? "People can reach you here while it is closed" : "Only while you have it open")), el("span", { class: `switch${on ? " on" : ""}`, "aria-hidden": "true" }));
        }),
    ];
};

/** "MAY RING YOU", for the same apps: off for every app until the account says so. */
const ringRows = (): Node[] => {
    const now = grants();
    const named = [...new Set([...Object.keys(now?.ring ?? {}), ...Object.keys(now?.reach ?? {}), ...peer.seen()])].filter(inDock).sort();
    if (!named.length) return [];
    return [
        el("div", { class: "rule" }),
        el("div", { class: "head" }, el("span", {}, "May ring you")),
        ...named.map((app) => {
            const on = mayRing(now, app);
            return el("button", { class: "item switch-row", type: "button", role: "switch", "aria-checked": String(on), "data-do": "ring", "data-app": app }, mark(app, appOf(app)?.name ?? app), el("div", {}, ...appSaid(app), el("small", {}, on ? "Rings here when somebody calls and it is closed. It may also reach you while closed" : "Does not ring while it is closed")), el("span", { class: `switch${on ? " on" : ""}`, "aria-hidden": "true" }));
        }),
    ];
};

/**
 * THE DOCK RINGS (ring.ts): its own bar over whatever is in front, and its own sound. The bar holds what the dock
 * knows and nothing else: the app, its account first; that the app says an account is calling; with video or not.
 * After "Stop ... ringing" it says what was done and where to undo it.
 */
let ringOff: string | undefined;
/** An app the person just took out of the dock, and what that withdrew (`withdrawFor`): said in the same bar, once. */
let withdrawn: { app: string; what: string[] } | undefined;
let ringSound: (() => void) | undefined;
let titleWas: string | undefined;
const ringHold = pressHold(ASK_HOLD_MS);
const rings = ringRouter<PageId>({
    // (ONLY THE APP'S OWN FRAME, made by the dock for an app that is IN THE ACCOUNT'S DOCK: an app the person took
    // out of it has no row in Settings to turn off, so it does not ring, whatever the file still says; signed in;
    // this device's supervisor is the account's; and the person gave the grant.)
    allowed: (app) => !!who && apart === undefined && hasGrants(app) && mayRing(grants(), app),
    shown: (id) => {
        const page = pages.get(id);
        return !!page && shownNow(page);
    },
    tell: (id, message) => {
        const shown = pages.get(id);
        shown?.frame.contentWindow?.postMessage(message, originOf(shown.app, here));
    },
    front: (app) => {
        closePanel();
        show(app, undefined, true);
    },
    changed: () => drawRing(),
});
function drawRing(): void {
    const bar = $("ring");
    const now = rings.ringing();
    if (now) ringOff = undefined;
    // THE SOUND, where the browser lets this page start one (the person has pressed in it at some time); and the
    // tab's title, which the tab strip shows whatever is in front.
    if (now && !ringSound) ringSound = maySound() === false ? () => undefined : ringAloud();
    if (!now && ringSound) {
        ringSound();
        ringSound = undefined;
    }
    if (now && titleWas === undefined) {
        titleWas = document.title;
        document.title = ringTitle(now);
        // (THE BAR TAKES NO PRESS FOR A MOMENT: the app chose when it came up. ring.ts `pressHold`.)
        ringHold.start();
        bar.classList.add("hold");
        window.setTimeout(() => void (ringHold.holds() || bar.classList.remove("hold")), ASK_HOLD_MS + 20);
    } else if (!now && titleWas !== undefined) {
        document.title = titleWas;
        titleWas = undefined;
    }
    bar.hidden = !now && !ringOff && !withdrawn;
    bar.dataset.sound = now ? String(maySound() !== false) : "";
    if (now) {
        const name = appOf(now.app)?.name;
        bar.dataset.app = now.app;
        bar.replaceChildren(
            el("span", { class: "grow", id: "ring-said" }, acct(now.app), name ? ` (“${plainName(name)}”): ` : ": ", acct(now.from), ringSaid(now.kind)),
            el("button", { class: "press", type: "button", "data-do": "ring-accept" }, "Accept"),
            el("button", { class: "press quiet", type: "button", "data-do": "ring-decline" }, "Decline"),
            el("button", { class: "ring-stop", type: "button", "data-do": "ring-off" }, `Stop @${now.app} ringing`),
        );
    } else if (ringOff) {
        bar.dataset.app = ringOff;
        bar.replaceChildren(
            el("span", { class: "grow", id: "ring-said" }, acct(ringOff), RING_OFF_SAID),
            el("button", { class: "press", type: "button", "data-do": "ring-settings" }, "Settings"),
            el("button", { class: "press quiet", type: "button", "data-do": "ring-ok" }, "OK"),
        );
    } else if (withdrawn) {
        bar.dataset.app = withdrawn.app;
        bar.replaceChildren(el("span", { class: "grow", id: "ring-said" }, "Removing ", acct(withdrawn.app), withdrawnSaid(withdrawn.what)), el("button", { class: "press quiet", type: "button", "data-do": "ring-ok" }, "OK"));
    } else bar.replaceChildren();
}
/**
 * THE PERSON JUST TOOK APPS OUT OF THE DOCK, in this page (the App Store's `changed`, and the dock's list before
 * and after it): that press also withdraws what those apps were allowed. The settings are written NOW, without
 * their entries, so that every device of the account reads a file without them, and the dock says what was
 * withdrawn. It is a second transaction after the store's own (the dock's list is the store's row on the chain;
 * the settings are a file of the account's), from the account's fuel like any change in Settings, and it is made
 * ONLY WHERE AN APP THAT WAS TAKEN OUT HAS SOMETHING: taking out an app that was allowed nothing writes nothing.
 * Where the write does not go through, this device still gives the app nothing (`removed`, `grants()`), and its
 * next Settings write carries the change.
 */
const withdrawFor = (gone: readonly string[]) => {
    if (!who || !settings || !dockRead) return;
    const got = settings.get();
    const said = gone.map((app) => ({ app, what: withdrawnOf(got, app) })).filter((one) => one.what.length);
    if (!said.length) return;
    const { drop } = grantsNow();
    if (Object.keys(drop).length) settings.set(drop);
    withdrawn = said[0];
    drawPanels();
    drawRing();
};
/** A listing's name as plain words: no control or direction characters, no quotes, not long. */
const plainName = (name: string) => name.replace(/[\p{Cc}\p{Cf}"“”]/gu, "").slice(0, 40);

/**
 * "MAY USE THE CAMERA AND MICROPHONE", for each app that could: those the account decided and those whose page asked
 * to be present at the introducer (an app that reaches people is the kind that calls). No app is on by default.
 */
const mediaRows = (): Node[] => {
    const now = grants();
    const named = [...new Set([...MEDIA_DEFAULT, ...Object.keys(now?.media ?? {}), ...peer.seen()])].filter(inDock).sort();
    if (!named.length) return [];
    return [
        el("div", { class: "rule" }),
        el("div", { class: "head" }, el("span", {}, "May use the camera and microphone")),
        ...named.map((app) => {
            const on = mayUseMedia(now, app);
            return el("button", { class: "item switch-row", type: "button", role: "switch", "aria-checked": String(on), "data-do": "media", "data-app": app }, mark(app, appOf(app)?.name ?? app), el("div", {}, ...appSaid(app), el("small", {}, on ? "For calls. Your browser still asks you first" : "Not allowed. Holds from the next time it is opened")), el("span", { class: `switch${on ? " on" : ""}`, "aria-hidden": "true" }));
        }),
    ];
};

const drawPanels = () => {
    for (const which of ["net", "me", "intro"] as const) {
        const section = $(`panel-${which}`);
        const open = panel === which && !!who;
        section.classList.toggle("open", open);
        section.toggleAttribute("inert", !open);
        // (Drawn while it is open; what it held stays while it goes away.)
        if (!open) continue;
        // (Not drawn again under a press that is on its way: only when what it says changed.)
        const kids = which === "net" ? netPanel() : which === "me" ? mePanel() : introPanel();
        const holder = el("div", {}, ...kids);
        if (section.dataset.html === holder.innerHTML) continue;
        const focused = section.contains(document.activeElement) ? (document.activeElement as HTMLElement) : undefined;
        const key = focused ? ["data-open", "data-do", "data-star", "data-switch"].map((name) => `${name}=${focused.getAttribute(name) ?? ""}`).join("|") : "";
        // WHAT THE PERSON HAS TYPED STAYS (the form of "Connections"): the panel is drawn anew whenever what it says
        // changes, which may be while they type (the settings file was read or written meanwhile), and a field's
        // text is not in what was compared. Field by field, by its id; the one that had the keyboard has it again.
        const typed = [...section.querySelectorAll<HTMLInputElement>("input[id]")].map((field) => ({ id: field.id, value: field.value, had: field === document.activeElement, from: field.selectionStart, to: field.selectionEnd }));
        section.dataset.html = holder.innerHTML;
        section.replaceChildren(...holder.childNodes);
        for (const was of typed) {
            const field = section.querySelector<HTMLInputElement>(`input[id="${was.id}"]`);
            if (!field) continue;
            field.value = was.value;
            if (was.had) {
                field.focus({ preventScroll: true });
                if (was.from !== null && was.to !== null) field.setSelectionRange(was.from, was.to);
            }
        }
        if (key) [...section.querySelectorAll<HTMLElement>("button, a")].find((b) => ["data-open", "data-do", "data-star", "data-switch"].map((name) => `${name}=${b.getAttribute(name) ?? ""}`).join("|") === key)?.focus({ preventScroll: true });
    }
};

// (A row of pwa.ts would now read differently: an install became possible, a new build is ready.)
pwa.onChange(() => drawPanels());

document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && panel) closePanel();
});

// ---------------------------------------------------------------------
// Input.

// (The form of "Connections": Return in a field is the press on "Add server", which the page hears as a click; the form goes nowhere.)
document.addEventListener("submit", (event) => event.preventDefault());

document.addEventListener("click", (event) => {
    const target = event.target as Element;
    const t = target.closest<HTMLElement>("[data-open],[data-do],[data-switch],[data-continue],[data-star],[data-add],[data-cat]");
    // (A press anywhere else than in what the bar opened closes it. Asked of the path the press came by: a row of
    // pwa.ts that redraws its panel under the press, "Install <network>" in Settings, is no longer in the page by now.)
    if (!t) return void (panel && !event.composedPath().some((node) => node instanceof Element && node.classList.contains("panel")) && closePanel());
    // THE ONE PRESS that enters this device's supervisor as the account (the dock's note, `apart`): a round at the
    // network's sign-in page as that account, at the top, which comes back to this address. For the account the node
    // already names it is the account's own confirmation (its passkey) and no more; nothing here signs anybody in.
    if (t.dataset.continue) {
        const name = t.dataset.continue;
        if (!who || apart === undefined || !isApp(name) || !partedNote(who, apart).presses.some((press) => press.account === name)) return;
        // (The account module's own round for "this app, as <name>": the same one the account sheet makes.)
        return void account.switchTo(name, { path: `${location.pathname}${location.search}${location.hash}` });
    }
    if (t.dataset.open) {
        // A tile is a link (it can be opened in another tab); a plain press stays here.
        if ((event as MouseEvent).metaKey || (event as MouseEvent).ctrlKey || (event as MouseEvent).shiftKey) return;
        event.preventDefault();
        closePanel();
        // (The person went somewhere by themselves: a welcome they were in is over.)
        endWelcome();
        if (active) dropWelcomePage(active);
        // (THE PERSON'S OWN PRESS on a row of the dock's: said as that where the app turns out not to be installed.)
        return show(t.dataset.open, t.dataset.path, true, undefined, "pressed");
    }
    // ("Get more apps", under the account's apps in the network's panel: the store's own page.)
    if (t.dataset.do === "net-store") {
        closePanel();
        endWelcome();
        return show(STORE_APP, "/", true);
    }
    // THE STORE, on the landing page: Add (the store's own action, as the account), and one of its categories.
    if (t.dataset.add) return addApp(t.dataset.add);
    if (t.dataset.cat !== undefined) {
        category = categories.includes(t.dataset.cat) ? t.dataset.cat : "";
        drawStore();
        return readStore();
    }
    // THE STAR beside an app, in the list of every app: the account's favourites, kept on this device.
    if (t.dataset.star) {
        toggleFavourite(desk, t.dataset.star, apps.map((a) => a.app));
        save();
        // (The list is one of the account's settings: the settings keep it.)
        if (settings) settings.set({ ...grantsNow().drop, favourites: desk.favs });
        return drawPanels();
    }
    // ANOTHER ACCOUNT OF THIS DEVICE: the network's own round, at the top, which comes back TO THIS ADDRESS. The dock
    // then starts as that account and every app's frame is loaded anew ("Start", below): the app that was open is
    // opened again where it was, as the new account, and says itself what that place is for them.
    if (t.dataset.switch) return void account.switchTo(t.dataset.switch, { path: hereNow() });
    switch (t.dataset.do) {
        case "desktop":
            closePanel();
            endWelcome();
            if (active) dropWelcomePage(active);
            save();
            drawDesktop();
            return showDesktop(true);
        case "account":
            if (!who) return void account.signIn({ path: hereNow() });
            return panel === "me" ? closePanel() : openPanel("me");
        case "net":
            if (!who) return;
            return panel === "net" ? closePanel() : openPanel("net");
        case "intro":
            return panel === "intro" ? closePanel() : openPanel("intro");
        case "intro-drop":
            return void (t.dataset.app && peer.dismiss(t.dataset.app));
        case "reach": {
            // THE ACCOUNT SAYS WHETHER AN APP MAY REACH IT WHILE CLOSED: one of its settings, and the dock is present
            // for the app, or not, from now.
            const app = t.dataset.app;
            if (!who || !settings || !app || !isApp(app) || switchHold.holds()) return;
            const { now, drop } = grantsNow();
            // (Off also stops it ringing: without being reached nothing arrives to ring for. desk.ts `withReach`.)
            settings.set({ ...drop, ...withReach(now, app, !mayReachClosed(now, app)) });
            if (!mayRing(grants(), app)) rings.revoked(app);
            peer.sync();
            drawPanels();
            return void document.querySelector<HTMLElement>(`#panel-me [data-do="reach"][data-app="${app}"]`)?.focus();
        }
        case "ring": {
            // THE ACCOUNT SAYS WHETHER THE DOCK RINGS FOR AN APP (ring.ts): one of its settings. On also lets the
            // app reach the account while closed (desk.ts `withRing`).
            const app = t.dataset.app;
            if (!who || !settings || !app || !isApp(app) || switchHold.holds()) return;
            const { now, drop } = grantsNow();
            settings.set({ ...drop, ...withRing(now, app, !mayRing(now, app)) });
            if (!mayRing(grants(), app)) rings.revoked(app);
            peer.sync();
            drawPanels();
            return void document.querySelector<HTMLElement>(`#panel-me [data-do="ring"][data-app="${app}"]`)?.focus();
        }
        case "ring-accept":
            return ringHold.holds() ? undefined : rings.accept();
        case "ring-decline":
            return ringHold.holds() ? undefined : rings.decline();
        case "ring-off": {
            // THE BAR'S OWN PRESS: this app rings no more. The bar then says what was done and where to undo it.
            const app = rings.ringing()?.app;
            if (!who || !settings || !app || ringHold.holds()) return;
            const { now, drop } = grantsNow();
            settings.set({ ...drop, ...withRing(now, app, false) });
            ringOff = app;
            rings.revoked(app);
            drawPanels();
            return drawRing();
        }
        case "ring-ok":
            withdrawn = undefined;
            ringOff = undefined;
            return drawRing();
        case "ring-settings":
            ringOff = undefined;
            drawRing();
            return openPanel("me", "settings");
        case "media": {
            // THE ACCOUNT SAYS WHETHER AN APP'S FRAME MAY ASK FOR THE CAMERA AND MICROPHONE: one of its settings.
            const app = t.dataset.app;
            if (!who || !settings || !app || !isApp(app) || switchHold.holds()) return;
            const { now, drop } = grantsNow();
            settings.set({ ...drop, media: { ...now.media, [app]: !mayUseMedia(now, app) } });
            drawPanels();
            return void document.querySelector<HTMLElement>(`#panel-me [data-do="media"][data-app="${app}"]`)?.focus();
        }
        case "close-panel":
            return closePanel();
        case "net-all":
            return openPanel("net", "all");
        case "net-about":
            return openPanel("net", "about");
        case "net-main":
            return openPanel("net");
        case "me-settings":
            return openPanel("me", "settings");
        case "me-connections":
            return openPanel("me", "connections");
        case "relay-add": {
            // ONE MORE SERVER OF THE PERSON'S OWN: taken only if it is a server's address (relays.ts), and nothing is sent to it.
            if (!who || !settings) return;
            const added = addRelay(relaysNow(), { url: $<HTMLInputElement>("relay-url").value, username: $<HTMLInputElement>("relay-user").value, credential: $<HTMLInputElement>("relay-pass").value });
            // (Said in the row itself, which is not drawn again: what was typed stays for the correction.)
            if (!added.ok) return void ($("relay-error").textContent = added.why);
            setRelays(added.relays);
            // (Taken: the form is empty for the next one.)
            for (const id of ["relay-url", "relay-user", "relay-pass"]) $<HTMLInputElement>(id).value = "";
            return drawPanels();
        }
        case "relay-on":
        case "relay-remove": {
            const url = t.dataset.url;
            if (!who || !settings || !url) return;
            const now = relaysNow();
            if (t.dataset.do === "relay-remove") relayTests.delete(url);
            setRelays({ ...now, servers: t.dataset.do === "relay-remove" ? now.servers.filter((server) => server.url !== url) : now.servers.map((server) => (server.url === url ? { ...server, on: !server.on } : server)) });
            drawPanels();
            return void [...document.querySelectorAll<HTMLElement>('#panel-me [data-do="relay-on"]')].find((b) => b.dataset.url === url)?.focus();
        }
        case "relay-test": {
            // THE PERSON ASKED: the one time a server is contacted from here. A gather with that server alone (relay-test.ts).
            const server = relaysNow().servers.find((of) => of.url === t.dataset.url);
            if (!server || relayTests.get(server.url) === "testing") return;
            relayTests.set(server.url, "testing");
            drawPanels();
            return void gatherWith(server).then((seen) => {
                relayTests.set(server.url, testVerdict(kindOf(server), seen));
                drawPanels();
            });
        }
        case "relay-first-host":
        case "relay-first-own":
            if (!who || !settings) return;
            setRelays({ ...relaysNow(), first: t.dataset.do === "relay-first-own" ? "own" : "host" });
            drawPanels();
            return void document.querySelector<HTMLElement>(`#panel-me [data-do="${t.dataset.do}"]`)?.focus();
        case "relay-only":
            if (!who || !settings) return;
            setRelays({ ...relaysNow(), relayOnly: !relaysNow().relayOnly });
            drawPanels();
            return void $("relay-only")?.focus();
        case "me-main":
            return openPanel("me");
        case "look-dark":
        case "look-auto":
        case "look-light":
            return choose(t.dataset.do.slice(5) as Appearance);
        case "forget-places":
            // (What the dock keeps of where each app was, for this account on this device. The apps that are open stay.)
            for (const app of Object.keys(desk.routes)) if (app !== active) delete desk.routes[app];
            save();
            forgot = true;
            return drawPanels();
        case "ask-close":
            return endAsking(true);
        case "carried-no":
            // (The place is let go; the person stays where they are, in the store.)
            carried = undefined;
            return draw();
        case "refused-ok":
            refused = undefined;
            return draw();
        case "outside-open":
            return openOutside();
        case "outside-no":
            return refuseOutside();
        case "outside-close":
            return closeOutside();
        case "sign-in":
            return void account.signIn({ path: `${location.pathname}${location.search}${location.hash}` });
        case "switch":
            return void account.switchTo(undefined, { path: hereNow() });
        case "manage":
            // "Account & keys": in the dock's frame, like an app (desk.ts `KEYS_APP`). While this device's supervisor is
            // not entered as the dock's account no page is shown in the frame, and it is the sign-in page's own tab.
            if (apart !== undefined || !who) return void account.manage({ path: `${location.pathname}${location.search}${location.hash}` });
            closePanel();
            endWelcome();
            return show(KEYS_APP, undefined, true);
        case "sign-out":
            return void account.signOut();
    }
});

// What a frame may say. Anything else is ignored.
window.addEventListener("message", (event: MessageEvent) => {
    const page = pageOfWindow(event.source);
    // Known by the window this page made, and by the origin the browser reports: the app's own.
    if (!page || event.origin !== originOf(page.app, here)) return;
    const app = page.app;
    // What the app's page asks of the supervisor, carried on a channel opened as that app's view (carry.ts).
    if (carry?.from(page.id, app, event.data)) return;
    // What the app's page asks of the introducer (peer.ts): THE APP IS THIS FRAME'S, whatever the message says. Not
    // for an approval page, which is on top of another app for one decision.
    if (!page.asked && peer.from(page.id, app, event.data)) return;
    // What the app's page asks of the dock's ring (ring.ts): the app's own frame only, never an approval page.
    if (rings.from(page.id, app, event.data, !!page.asked)) return;
    const m = event.data as { dock?: unknown; type?: unknown; height?: unknown; path?: unknown; title?: unknown; how?: unknown; app?: unknown; want?: unknown; account?: unknown; href?: unknown } | null;
    if (!m || m.dock !== 1 || typeof m.type !== "string") return;
    // AN APPROVAL PAGE, on top of another app: it is told who is signed in and that the dock carries its calls,
    // and nothing else it says is acted on (it has no place in the address, opens nothing, starts no round).
    if (page.asked) {
        if (m.type === "hello") {
            if (asking?.frame === page.frame) {
                asking.greeted = true;
                // (Said after the wait ran out, by a slow page: it is there after all.)
                page.frame.hidden = false;
            }
            const shown = shownNow(page);
            front.greeted(page.id, shown);
            page.frame.contentWindow?.postMessage({ dock: 1, type: "hello", account: who, supervisor: true, carries: CARRIES, preferences: preferences.current, scheme: preferences.scheme, shown }, originOf(app, here));
            drawAsking();
        }
        return;
    }
    switch (m.type) {
        case "hello": {
            greeted.set(app, Date.now());
            delete page.frame.dataset.waiting;
            // (Said after the wait ran out, by a slow page: the page is there after all.)
            if (silent.delete(app) && app === active) draw();
            // (THE LOOK: the account's preferences, which every page under the bar takes from this word; `scheme` is
            // what they come to here, for a page built against the library from before them.)
            // (SHOWN OR NOT: a page loaded in the back, or under a hidden tab, starts knowing it; `tellShown` says every change.)
            const shown = shownNow(page);
            front.greeted(page.id, shown);
            tell(app, { type: "hello", account: who, supervisor: !!carry, carries: CARRIES, preferences: preferences.current, scheme: preferences.scheme, shown });
            return void keyboardTo(app);
        }
        case "height":
            // KEPT, AND NOT USED TO SIZE THE FRAME. The mock made each frame as tall as its page, so that the
            // tab has one scroll bar. Tried with the real apps, that breaks what they place against the window:
            // a dialog or a notice (`position: fixed`) is centred in the whole height of the page, off the
            // screen in a long one, and a header that stays in view while the page scrolls no longer does. So
            // an app's frame is the size of the stage and the app scrolls inside it, as it does in a tab of its
            // own. What the page says of its height is what a small view of an app on the desktop would need.
            if (typeof m.height === "number" && Number.isFinite(m.height) && m.height >= 0) heights.set(app, Math.min(m.height, 200_000));
            return;
        case "route": {
            // ("Account & keys" has one place in the dock, whatever its page says of its own address.)
            if (!isRoute(m.path) || app === KEYS_APP) return;
            desk.routes[app] = m.path;
            titles.set(app, said(m.title));
            // (The store's page went elsewhere than the app a place is kept for: the place is let go.)
            if (app === STORE_APP && carried && !atListing(m.path, carried.app)) {
                carried = undefined;
                draw();
            }
            // (Its own icon, where its page carries one: shown from now on, and kept.)
            const icon = (m as { icon?: unknown }).icon;
            if (isIcon(icon) && icons[app] !== icon) {
                icons[app] = icon;
                try {
                    localStorage.setItem(ICONS_KEY, JSON.stringify(icons));
                } catch {
                    // Not kept.
                }
                drawDesktop();
                draw();
            }
            save();
            if (app === active) {
                // The frame's own moves are the tab's history already (a frame's entries are the tab's): this
                // entry's address is brought in line, and nothing is added.
                const url = placeOf(app, m.path);
                if (url !== `${location.pathname}${location.search}${location.hash}`) history.replaceState(null, "", url);
                draw();
            }
            return;
        }
        case "open-app":
            // Only the app in front may bring another forward. One that is not among the dock's apps (an
            // account's own site, an app the dock does not list) has a tab of its own.
            if (app !== active || !isApp(m.app)) return;
            // THE DOCK ITSELF: Home. (For the app a welcome stands at: that step is done. "The welcome", above.)
            // ITS SETTINGS, where the app in front asked for them (`dock.settings()`: it told the person what to
            // allow there): the dock's own panel over that app. Nothing is changed by the asking.
            if (m.app === DOCK_APP && m.path === DOCK_SETTINGS_PATH) return settingsAsked();
            if (m.app === DOCK_APP) return homeAsked(app);
            return openFor(app, m.app, isRoute(m.path) ? m.path : undefined);
        case "leave":
            // The app in front shows a page of its own at the top of the tab (desk.ts `appMayLeave`).
            if (app === active && appMayLeave(app, m.href, here)) location.assign(m.href);
            return;
        case "open-link":
            // A link in the app in front that opens a tab of its own: the frame may open no window, so the dock
            // does, for an ordinary web address, and the browser allows it only while the person's press is fresh.
            // ONE THAT NAMES ANOTHER APP THE DOCK SHOWS IS SHOWN HERE, whatever window the link asked for: a window
            // of its own is, for an installed dock, the person handed to their browser (the owner met exactly that
            // at the store's "Open", 2026-12-11). Only an address the dock cannot show gets a tab.
            if (app !== active || typeof m.href !== "string" || m.href.length > MAX_ROUTE) return;
            {
                const at = appAt(m.href, here);
                if (at && at.app !== app && isListed(at.app)) return show(at.app, at.path, true, app);
            }
            return ownTab(m.href);
        case "account":
            // The person pressed, in the app in front, for a round only a top-level page can make.
            if (app !== active) return;
            if (m.want === "sign-in" || m.want === "switch") return who ? openPanel("me") : void account.signIn({ path: hereNow() });
            if (m.want === "manage") return show(KEYS_APP, undefined, true);
            // "Account & keys" asks for the tab: for the passkey (always used on the vault's own page) or a step of the sign-in page (desk.ts `keysMayGo`).
            if (m.want === "go") return void (app === KEYS_APP && keysMayGo(m.href, here) && location.assign(m.href));
            if (m.want === "sign-out") return openPanel("me");
            return;
        case "window":
            // A page of another network, asked for by the app in front: see "another network".
            if (app === active) wantOutside(app, m as { id?: unknown; href?: unknown });
            return;
        case "window-post":
            return postOutside(app, m as { id?: unknown; data?: unknown });
        case "window-close":
            if (outside?.app === app && outside.id === (m as { id?: unknown }).id) closeOutside();
            return;
        case "session":
            // WHO THE APP'S OWN HOST SAYS IS SIGNED IN THERE: NOT ACTED ON (a page built against the library of before
            // 2026-12-10 still says it). The dock's session serves every app in it: the page runs as the dock's
            // account through the dock's one supervisor, whoever its own host is entered as or nobody, and no round
            // is asked for. README, decision 2, says what that rests on and what it gives up.
            return;
    }
});

window.addEventListener("popstate", () => {
    const at = parse(location.pathname, location.search, location.hash);
    // (Back or Forward during a welcome, to anywhere but the step it stands at: the person left it.)
    if (desk.welcome && welcomeStep()?.app !== at?.app) endWelcome();
    if (at && who) {
        // The frame is where the browser put it (its own entries are the tab's); one that is not loaded starts there.
        // (Through `show` for one that is not loaded: only an app in the list.)
        if (frames.has(at.app) && mayShow(at.app)) {
            opened(desk, at.app, undefined);
            stray = undefined;
            if (at.app !== STORE_APP) carried = undefined;
            active = at.app;
            save();
            draw();
        } else show(at.app, at.path, false);
    } else {
        drawDesktop();
        showDesktop(false);
    }
});

let resizing = 0;
window.addEventListener("resize", () => {
    cancelAnimationFrame(resizing);
    resizing = requestAnimationFrame(() => draw());
});

// ---------------------------------------------------------------------
// ASKING. Another app's plugin needs the person's decision before it does
// what the app in front asked of it (the wallet, asked by the bridge to
// move tokens). The supervisor says so on the channel of the page that
// asked (`dock-present`: whose plugin, and that plugin's id for its own
// record). The dock then puts THAT APP'S OWN approval page on top:
//   https://<that app>.<network>/approve.html?request=<id>&user=<account>
// THE ADDRESS IS THE DOCK'S: the app from the supervisor's word, a fixed
// path, the id in the form of an id, the dock's own account. Nothing a page
// said is in it. The dock draws the bar over the page (whose page it is,
// and who asked) and NOTHING inside it: the question is the owning app's.
// The call that asked is held by the supervisor meanwhile. When the owning
// app's plugin says the decision is made (`dock-dismiss`), the page comes
// down and the call is answered. If the person closes the page instead,
// the supervisor is told (`undecided`) and the call is answered with the
// owning app's own refusal. One at a time: a second is refused the same way.

type Asking = Asked & { frame: HTMLIFrameElement; greeted: boolean; timer: number };
let asking: Asking | undefined;

/** The dock's words over an approval page: both apps by their accounts first (arrive.ts `askingWords`). */
const wordsOfAsking = (of: { app: string; askerApp: string }) => askingWords({ app: of.app, name: appOf(of.app)?.name ?? "", asker: { app: of.askerApp, name: appOf(of.askerApp)?.name ?? "" } });

const drawAsking = () => {
    if (!asking) return;
    const words = wordsOfAsking(asking);
    $("ask-mark").replaceChildren(mark(asking.app, appOf(asking.app)?.name ?? asking.app));
    $("ask-app").textContent = words.app;
    $("ask-why").textContent = words.why;
    const waiting = $("ask-body").querySelector(".waiting");
    if (asking.greeted) waiting?.remove();
};

const ask = (asked: Asked) => {
    if (!who) return;
    // One at a time, and ONLY FOR THE APP IN FRONT: a page the person is not looking at raises nothing over the one
    // they are looking at, and is not brought forward for it. Only an app the account has installed is put on top.
    //
    // THE SAME REQUEST, SAID AGAIN while its page is up, is that page's: nothing is refused and nothing new is shown.
    // An app that asks for many things at once (Forum: a profile for every account on the page) has each of its
    // calls held for the ONE decision, and the owning app's plugin says `present` for each. Answering the second
    // with `undecided` told the supervisor that NOTHING was decided for that request: it forgot the page it had
    // shown, every waiting call was refused, and the page then stayed up after the person answered, with nobody
    // waiting for it (seen with Forum and Profiles, 2026-12-10).
    if (asking && asking.app === asked.app && asking.request === asked.request && asking.channel === asked.channel) return;
    // ONLY A PAGE OF AN APP THE ACCOUNT HAS INSTALLED (arrive.ts `mayPutOnTop`: the rule a frame on the stage is made
    // by, `mayShow`). An app the store lists that the person has not added is not framed here either: the call is
    // answered with its own refusal.
    const now = { asking: !!asking, active, loaded: (app: string) => frames.has(app), mayShow };
    if (!mayPutOnTop(asked, now)) {
        // THE PERSON IS TOLD where the one reason is that the app is not installed (`refused`, drawn by `drawBar`): the
        // asking app's call fails with the owning app's refusal, and without a word they would not know why.
        if (refusedForNotInstalled(asked, now)) {
            refused = { app: asked.app, askerApp: asked.askerApp };
            draw();
        }
        return void carry?.undecided(asked);
    }
    const frame = document.createElement("iframe");
    frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-forms");
    frame.title = wordsOfAsking(asked).title;
    const mine: Asking = { ...asked, frame, greeted: false, timer: 0 };
    asking = mine;
    frame.src = `${originOf(asked.app, here)}/approve.html?${new URLSearchParams({ request: asked.request, user: who })}`;
    const id = nextPage++;
    pages.set(id, { app: asked.app, frame, asked });
    // THE PAGE NEVER SAID HELLO: it did not load (the app has no approval page, the node did not serve it, the
    // browser would not draw it). The dock cannot see which, and says only what it knows: nothing can be answered
    // here and nothing was decided. IT SENDS NOBODY ANYWHERE. (It used to say "<App> has not been opened as <you>
    // on this device yet" with a button that took the whole tab through the sign-in page to the owning app's front
    // page: for an app with no /approve.html that was untrue, lost the person's place, and led back to the same
    // panel every time. 2026-12-10.) The asking app goes on without the answer when the panel is closed.
    mine.timer = window.setTimeout(() => {
        if (asking !== mine || mine.greeted) return;
        const words = wordsOfAsking(mine);
        frame.hidden = true;
        $("ask-body").prepend(
            el(
                "div",
                { class: "waiting" },
                el("p", {}, words.noPage),
                el("p", { class: "hint" }, words.undecided),
                el("button", { class: "press", "data-do": "ask-close" }, words.back),
            ),
        );
    }, HELLO_WAIT_MS + 1500);
    $("ask-body").replaceChildren(frame);
    // The page is where the person's next press goes: it is given the keyboard and the window's focus as it comes
    // up, so that its own "wait a moment before Approve can be pressed" starts now and not at the first press.
    //
    // AND IT TAKES NO PRESS FOR A MOMENT AFTER IT APPEARS (`ASK_HOLD_MS`): the asking page chose when this came up,
    // and a press the person was already making for that page must not land on this one's button. Until then the
    // page is not given the pointer or the keyboard.
    $("ask").classList.add("hold");
    frame.addEventListener("load", () => {
        if (asking !== mine) return;
        window.setTimeout(() => {
            if (asking !== mine) return;
            $("ask").classList.remove("hold");
            frame.focus();
            frame.contentWindow?.focus();
        }, ASK_HOLD_MS);
    });
    drawAsking();
    draw();
};

/** The approval page comes down. `undecided`: the person closed it, and the supervisor is told nothing was decided. */
const endAsking = (undecided: boolean) => {
    const was = asking;
    if (!was) return;
    asking = undefined;
    clearTimeout(was.timer);
    $("ask").classList.remove("hold");
    if (undecided) carry?.undecided(was);
    forget(was.frame);
    was.frame.remove();
    $("ask-body").replaceChildren();
    draw();
};

// ---------------------------------------------------------------------
// ANOTHER NETWORK. An app here sometimes has to talk to a page of another
// network (the bridge asking the other chain's bridge whether a transfer
// would be received). That page must run AS THE PERSON SIGNED IN THERE,
// which only a window of its own gives it: a frame of another site gets no
// session. A framed app can open no window and must not hold one. So it
// asks the dock, and:
//   1. THE DOCK ASKS THE PERSON, in its own bar: which app wants to open
//      which host. Nothing is opened until the person presses Open.
//   2. THE WINDOW IS OPENED ON THAT PRESS, by a small frame of the dock's
//      own (opener.ts says why, and what was measured: in Chromium the
//      window then cannot send this tab anywhere; in Firefox it still can,
//      a risk the design accepts and says).
//   3. THE DOCK TELLS THAT WINDOW WHICH APP ASKED, in a message of its own
//      (`{ dock: 1, type: "from", app }`), in answer to the first thing the
//      window says: every message the window gets comes from the dock's
//      origin, so the dock's word is how it knows which app of this
//      network it is talking to.
//   4. MESSAGES PASS THROUGH THE DOCK, unchanged, origins checked both
//      ways, and ONLY BETWEEN THAT WINDOW AND THE APP THAT ASKED FOR IT:
//      what the app sends is posted to that window AT THAT ORIGIN ONLY;
//      what arrives is taken only from that window with that origin, as the
//      browser reports them, and handed to that app and to no other. The
//      dock reads none of it.
// Only an `https` address that is not this network's own; one at a time.

/**
 * AN APPROVAL THAT WAS NOT ASKED FOR, because the app whose answer was needed is not one of the account's (`ask`):
 * said in the dock's bar over the app that asked, in the dock's own words (arrive.ts `refusedWords`), until the
 * person says OK, goes elsewhere, or adds the app. Which app, and which asked: the supervisor's word and the dock's
 * own frame, as for the approval page itself.
 */
let refused: { app: string; askerApp: string } | undefined;
/** What an app asked for and the person has not answered yet. */
let wanted: { app: string; id: number; href: string; origin: string } | undefined;
let outside: (Outside & { opened: OpenedWindow; host: string; named: boolean; watch: number }) | undefined;

const drawBar = () => {
    const bar = $("bar");
    if (wanted) {
        const host = new URL(wanted.href).host;
        const words = outsideWords({ app: wanted.app, name: appOf(wanted.app)?.name ?? "", host });
        bar.replaceChildren(
            el("span", { class: "grow" }, el("b", {}, words.who), words.opens, el("b", {}, host), ` in a new window.`),
            el("button", { class: "info", type: "button", "aria-label": "What this means", "data-tip": "That page belongs to another network. You may be asked to sign in there. It can only exchange messages with the app that asked." }),
            el("button", { class: "press", "data-do": "outside-open" }, "Open"),
            el("button", { class: "press quiet", "data-do": "outside-no" }, "Not now"),
        );
    } else if (refused) {
        const words = refusedWords({ app: refused.app, name: storeKnown.get(refused.app)?.name ?? "", asker: { app: refused.askerApp, name: appOf(refused.askerApp)?.name ?? "" } });
        bar.replaceChildren(
            el("span", { class: "grow", id: "refused" }, el("b", {}, words.said), " ", words.then),
            // (The person's own press: the store's page of the app, where they may add it. `show`, "pressed".)
            ...(storeKnown.has(refused.app) ? [el("button", { class: "press", type: "button", "data-open": STORE_APP, "data-path": storePage(refused.app) }, words.store)] : []),
            el("button", { class: "press quiet", type: "button", "data-do": "refused-ok" }, words.ok),
        );
    } else bar.replaceChildren();
    // WHILE THAT WINDOW IS OPEN, the dock says so IN ITS OWN HEADER, for as long as the window lives, whichever app
    // is in front: never over an app's page (for the bridge the window stays open the whole visit).
    const open = $("win");
    open.hidden = !outside;
    document.body.toggleAttribute("data-win", !!outside);
    if (outside)
        open.replaceChildren(
            el("span", { class: "win-text", title: outsideWords({ app: outside.app, name: appOf(outside.app)?.name ?? "", host: outside.host }).openFor }, el("b", {}, outside.host), ` is open in another window`),
            el("button", { class: "win-close", type: "button", "data-do": "outside-close", "aria-label": `Close the window of ${outside.host}`, title: "Close that window" }, "×"),
        );
    else open.replaceChildren();
};

const wantOutside = (app: string, m: { id?: unknown; href?: unknown }) => {
    if (typeof m.id !== "number") return;
    const to = outsideAddress(m.href, here);
    if (!to || wanted || outside) return void tell(app, { type: "window-refused", id: m.id, why: to ? "another window is open" : "not an address of another network" });
    wanted = { app, id: m.id, href: to.href, origin: to.origin };
    draw();
};

const refuseOutside = () => {
    if (!wanted) return;
    tell(wanted.app, { type: "window-refused", id: wanted.id, why: "not opened" });
    wanted = undefined;
    draw();
};

/** On the person's press, and inside it: the browser opens a window only then. */
const openOutside = () => {
    const want = wanted;
    if (!want) return;
    wanted = undefined;
    const open = ($<HTMLIFrameElement>("opener").contentWindow as Window | null)?.openFor;
    const opened = open?.(want.href, want.origin, (data) => fromOutside(want.id, data));
    if (!opened) {
        tell(want.app, { type: "window-refused", id: want.id, why: "the browser did not open a window" });
        return draw();
    }
    const mine = { app: want.app, id: want.id, origin: want.origin, opened, host: new URL(want.href).host, named: false, watch: 0 };
    // The person closed it: the app is told.
    mine.watch = window.setInterval(() => {
        if (outside === mine && opened.closed) closeOutside();
    }, 500);
    outside = mine;
    tell(want.app, { type: "window-opened", id: want.id });
    draw();
};

const closeOutside = () => {
    if (wanted) refuseOutside();
    const was = outside;
    if (!was) return;
    outside = undefined;
    clearInterval(was.watch);
    was.opened.close();
    tell(was.app, { type: "window-closed", id: was.id });
    draw();
};

/** The app's message for that window: posted to it at its own origin, unchanged, and only by the app it was opened for. */
const postOutside = (app: string, m: { id?: unknown; data?: unknown }) => {
    if (!outside || outside.app !== app || outside.id !== m.id) return;
    outside.opened.post(m.data);
};

/** A message from that window (opener.ts took it only from that window at its origin): handed to the app that asked. */
const fromOutside = (id: number, data: unknown) => {
    if (!outside || outside.id !== id) return;
    // The first thing it says is answered with the dock's own word on which app asked, before anything of the app's.
    if (!outside.named) {
        outside.named = true;
        outside.opened.post({ dock: 1, type: "from", app: outside.app });
    }
    tell(outside.app, { type: "window-message", id, data });
};

// ---------------------------------------------------------------------
// Start, and every change of the account.

let begun = false;
const start = (account_: string | null) => {
    if (begun && account_ === who) return;
    begun = true;
    // Another account (or nobody): nothing of the last one stays loaded, and nothing of its figures stays in the bar.
    unloadAll();
    closePanel();
    carry?.forgetOwn();
    fuel = undefined;
    money = undefined;
    sysToken = 0;
    active = undefined;
    stray = undefined;
    pending = undefined;
    carried = undefined;
    // (The dock's list is the account's own: nothing of the last account's stays.)
    apps = [];
    removed = [];
    appsRead = false;
    dockRead = false;
    fresh = {};
    listHeld = false;
    settingsHeld = false;
    seenNow = undefined;
    blockKnown = Promise.resolve();
    lastHandle = undefined;
    storeKnown.clear();
    storeAskedOf.clear();
    storeAsking.clear();
    refused = undefined;
    featured = [];
    listed = undefined;
    listedMore = false;
    storeSaid = "";
    category = "";
    adding = undefined;
    listAsk++;
    // (Another account, or nobody: the last one's connection to the introducer is closed and nothing of it is kept.)
    if (who !== account_) peer.reset();
    if (who !== account_) rings.reset();
    who = account_;
    // (What the supervisor's frame said was said of the dock as it was: it is asked again, below.)
    device = undefined;
    apart = undefined;
    desk = who ? deskOf(stored, who) : { open: [], routes: {} };
    takeSettings();
    draw();
    drawDesktop();
    if (!who) return;
    carry ??= startCarrier(originOf("supervisor", here), {
        tell: (id, message) => {
            const shown = pages.get(id);
            shown?.frame.contentWindow?.postMessage(message, originOf(shown.app, here));
        },
        who: () => who,
        present: (asked) => ask(asked),
        dismiss: (app, request) => {
            if (asking && asking.app === app && asking.request === request) endAsking(false);
        },
        // (Not for any app while this device's supervisor is not entered as the dock's account. Who an app's own
        // host is entered as is not asked: the channel is the dock's account's, and the supervisor holds it to that.)
        // (The dock itself is one of them: its own plugin keeps its settings file.)
        // A PAGE is spoken for by the rule its frame is made by (`mayShow`: installed, or the dock's own two): an app
        // the store lists that the account has not added has nothing carried, whatever frame of it there were.
        serves: (app) => apart === undefined && (mayShow(app) || app === DOCK_APP),
        // THE DOCK'S OWN QUESTIONS go to any app the store lists (the fuel, the balance, the store itself).
        asks: (app) => apart === undefined && (isListed(app) || app === DOCK_APP),
        device: onDevice,
    });
    if (!listening) {
        listening = true;
        // (The account paid for a transaction, or its balance moved: the bar's figures are asked for again.)
        carry.on(FUEL_APP, "billed", readSoon);
        carry.on(WALLET_APP, "balance_changed", readSoon);
        // (The account added or removed an app, here or in the store's own page: its dock is asked for again.)
        // An app that is gone from the list by this change was taken out BY THE PERSON, HERE, NOW: what it was
        // allowed goes with it (`withdrawFor`).
        carry.on(STORE_APP, "changed", () => {
            const had = dockRead ? apps.map((a) => a.app) : undefined;
            void readDock().then((read) => {
                if (read && had) withdrawFor(had.filter((app) => !inDock(app)));
                drawStore();
            });
        });
        // (The account's contacts changed: who may reach it, and who is told it is here, is asked again.)
        carry.on(CONTACTS_APP, "contacts_changed", () => peer.contactsChanged());
    }
    // WHO THIS DEVICE'S SUPERVISOR SAYS THE DOCK IS: asked now, before any app's page is told anything.
    carry.askDevice();
    void carry.networkName().then((name) => {
        if (!name) return;
        networkName = name;
        drawDesktop();
        draw();
    });
    // The accounts the dock has been open as in this browser: asked for now, to be there when the sheet is opened.
    // (After the one frame is made: the account module speaks to that same frame, and makes none of its own.)
    void account.accounts;
    // (The settings file's handle, asked of the node now: its answer also says the node's block, `readDock`.)
    const handleAsked = askHandle();
    blockKnown = handleAsked.then(
        () => undefined,
        () => undefined,
    );
    const at = parse(location.pathname, location.search, location.hash);
    if (at) show(at.app, at.path, false);
    const as = who;
    // THE TWO FACTS (fresh.ts), asked now, by this page itself, side by side, of the store and of the Files app
    // (through the dock's own host: no user goes with them, and none is needed):
    // whether what this device remembers of the account's list and of its settings still holds. Each is judged
    // against what was remembered WHEN THE DOCK STARTED (the two answers may be a block apart).
    fresh = keptFresh(localStorage.getItem(FRESH_KEY), as);
    const remembered = fresh;
    void (listStampAsked(window) ? askListStamp(pageFetch, `/proxy/${STORE_APP}`, as) : Promise.resolve(undefined)).then((stamp) => {
        if (who !== as) return;
        sawBlock(stamp?.block);
        if (dockRead || !listHolds(remembered, stamp) || !keptDock(localStorage.getItem(DOCK_KEY), as)) return;
        // THE COPY OF THE LIST HOLDS: what waited for the store's answer is shown now, by the copy.
        listHeld = true;
        const waited = pending;
        if (!waited || !appsRead) return void draw();
        pending = undefined;
        if (!waited.asker || active === waited.asker) show(waited.app, waited.path, waited.push, waited.asker, waited.how);
    });
    void handleAsked.then((handle) => {
        if (who !== as || settingsGate.open || !settingsHold(remembered, handle)) return;
        // (A file there is must have its copy here; "no file" is the defaults, which need none.)
        if (handle?.value !== "" && localStorage.getItem(settingsKeyOf(as)) === null) return;
        // THE COPY OF THE SETTINGS HOLDS: the frames that waited for the file's reading are made now, from the copy.
        settingsHeld = true;
        settingsGate.lift();
    });
    /** Whether the store was asked for this account's apps, and whether the rest of the start (below) was done. */
    let storeAsked = false;
    let settled = false;
    const known = () => {
        if (who !== as) return;
        // THE STORE ALONE SAYS WHICH APPS ARE THE ACCOUNT'S. It is asked now. Until it answers, the dock goes by the
        // device's copy of its last answer for this account, so that a visit after the first is not held up; on a
        // first visit nothing is known yet, and what the address asked for waits for the answer (`readDock` comes
        // back here). Nothing else stands in for the store.
        if (!dockRead) {
            const kept = who ? keptDock(localStorage.getItem(DOCK_KEY), who) : undefined;
            if (!storeAsked) {
                storeAsked = true;
                readDockSoon(() => known());
                // (After the list's own question, which waits for the node's block, `readDock`: the list is what
                // the frame waits for, and it goes first on the connection that is open.)
                void blockKnown.then(() => who === as && readStore());
            }
            if (!kept) return void drawDesktop();
            apps = kept;
        }
        // (What waited for the store's answer, `show`: shown now, by the list the store just gave.)
        const waited = dockRead ? pending : undefined;
        if (waited) pending = undefined;
        if (settled) {
            drawDesktop();
            draw();
            return void (waited && (!waited.asker || active === waited.asker) && show(waited.app, waited.path, waited.push, waited.asker, waited.how));
        }
        settled = true;
        appsRead = true;
        // WHAT WAS KEPT FROM BEFORE is held to the list too: an app that is not one of the network's is not kept open.
        desk.open = desk.open.filter(mayShow);
        for (const app of Object.keys(desk.routes)) if (!mayShow(app)) delete desk.routes[app];
        save();
        drawDesktop();
        draw();
        const wanted = waited ?? pending;
        pending = undefined;
        if (wanted) show(wanted.app, wanted.path, wanted.push, wanted.asker, wanted.how);
        // A WELCOME: asked for by this address (`/?welcome=<inviter>`), or one this account was in the middle of
        // and the tab is at the dock's own page again. (At an app's address the app is shown: the step itself, or
        // wherever the person went.)
        const asked = who ? welcomeAsked(location.pathname, location.search, who) : undefined;
        if (asked) history.replaceState(null, "", "/");
        if (asked && !asked.inviter) {
            desk.welcome = asked;
            save();
        } else if (asked) {
            // AN INVITER IS NAMED: a claim, until the invite's own record bears it out (invited.ts). Until then, and
            // if it does not, this is the landing page and nothing is said of anybody.
            const account = who;
            delete desk.welcome;
            save();
            void invitedBy(asked.inviter, asked.invite, account).then((invited) => {
                // (Only if the account is still the one asked about and the person went nowhere meanwhile.)
                if (!invited || who !== account || active || desk.welcome || location.pathname !== "/") return;
                desk.welcome = asked;
                save();
                stepWelcome();
            });
        }
        if (desk.welcome && !wanted && location.pathname === "/") stepWelcome();
        void readFigures();
    };
    known();
};

/**
 * THE SUPERVISOR'S FRAME SAYS WHO THE DOCK IS ENTERED AS ON THIS DEVICE (carry.ts: its answer on the dock's own
 * channel, and the state of every host a channel of the dock's is attached to; the page whose channel said another
 * account or nobody was not told).
 *
 * - The dock's account: nothing to do; if the two had parted, they no longer do, and the app in front is loaded.
 * - ANOTHER ACCOUNT, OR NOBODY: every app's frame is discarded at once (none goes on showing or acting as the
 *   account that was left, and none is left to draw a "Sign in" of its own). THE NODE IS ASKED AGAIN who this page's
 *   host is entered as: the usual case is that the account was switched or signed out in another tab, the node
 *   says so too, and the dock starts again as whoever that is. If the node still says the account the dock shows,
 *   the two keepers have parted (desk.ts `parted`): the dock says so, with the one press, and loads no app until
 *   the supervisor's frame says the dock's account.
 */
let settling = false;
const onDevice = (user: string) => {
    device = user;
    const how = parted(who, device);
    if (how === "unknown") return;
    if (how === "agree") {
        // (The supervisor's frame is this account's: the account's settings file can be read now, and the dock is
        // present at the node's introducer for the apps that may reach the account.)
        if (syncedAt === 0) syncSettings();
        peer.sync();
        if (apart === undefined) return;
        apart = undefined;
        drawDesktop();
        void readFigures();
        return active ? show(active, undefined, false) : draw();
    }
    // (Said already, or being put right.)
    if (apart === user || settling) return;
    const at = active ? { app: active, path: desk.routes[active] } : undefined;
    const asked = who;
    // (This device's supervisor is not the dock's account's: the dock holds no connection as it.)
    peer.reset();
    rings.reset();
    unloadAll();
    draw();
    settling = true;
    void account.refresh().then((now) => {
        settling = false;
        // (The node could not be asked: it is taken to say what it said.)
        const node = now === undefined ? asked : now;
        if (node !== who) {
            // The node follows the supervisor (a switch or a sign-out in another tab): the dock starts again.
            begun = false;
            start(node);
            if (at && who) show(at.app, at.path, false);
            return;
        }
        if (parted(who, device) === "agree") return void (at && show(at.app, at.path, false));
        apart = device;
        draw();
    });
};

// For a test, and for anybody looking: what the dock has.
(window as unknown as { __home: object }).__home = {
    get account() {
        return who;
    },
    get active() {
        return active;
    },
    get open() {
        return [...desk.open];
    },
    get stray() {
        return stray?.app;
    },
    /** What the device remembers and whether the chain vouched for it since the dock started (fresh.ts). */
    get fresh() {
        return { list: listHeld, settings: settingsHeld, kept: { ...fresh }, seen: seenNow ?? null };
    },
    /** The place the dock keeps while the store's page of an app that is not installed is shown (README, decision 45); null: none. */
    get carried() {
        return carried ? { app: carried.app, path: carried.path, asker: carried.asker ?? null, how: carried.how ?? null, cut: carried.cut ?? null } : null;
    },
    get routes() {
        return { ...desk.routes };
    },
    /**
     * A message envelope packed by the dock's own records (peer-schema-codec.ts), as an array of bytes: for a walk,
     * which has no psio of its own. (It gives nobody anything: a page packs its own envelopes, and what the dock
     * passes is decided by the app's published schema, not by who packed.)
     */
    envelope: (app: string, type: string, more: { version?: number; sealed?: boolean; text?: string; id?: number } = {}) =>
        import("./peer-schema-codec").then((m) =>
            Array.from(m.MessageEnvelope.encodeChecked({ app, type, version: more.version ?? 1, sealed: more.sealed ?? false, body: new TextEncoder().encode(more.text ?? ""), id: more.id === undefined ? null : BigInt(more.id) })),
        ),
    get frames() {
        return [...frames.keys()];
    },
    get titles() {
        return Object.fromEntries(titles);
    },
    get heights() {
        return Object.fromEntries(heights);
    },
    /** The apps whose page did not come up in its frame. (`others`: always empty since 2026-12-10; it was who each app's own host was entered as, for the round per app that is gone.) */
    get silent() {
        return [...silent];
    },
    get others() {
        return {};
    },
    get oneSupervisor() {
        return !!carry;
    },
    /** Whether the network has the app store (undefined: not said yet), whether it has answered this account's apps, and the dock's apps. */
    get store() {
        return { on: true, read: dockRead, apps: apps.map((a) => a.app), listed: (listed ?? []).map((c) => c.account), featured: featured.map((c) => c.account), categories: [...categories] };
    },
    /** Who this device's supervisor says the dock is ("": nobody; undefined: not said), and whether the dock holds its apps back for it. */
    get device() {
        return device;
    },
    get apart() {
        return apart;
    },
    /** What the bar has open ("net", "me"), the account's fuel in percent ("none": the network does not bill), its balance of the system token as shown, and its favourites. */
    get panel() {
        return panel ?? null;
    },
    get fuel() {
        return fuel === undefined ? null : fuel === "none" ? "none" : fuel.percent;
    },
    get money() {
        return money ?? null;
    },
    get favourites() {
        return favouritesOf(desk, apps.map((a) => a.app));
    },
    /** The account's settings as this page has them, and whether they are the account's file's (`synced`) or have a change the file lacks. */
    get settings() {
        return { synced, unwritten: settings?.unwritten ?? false, remote: settings?.remote ?? false, values: settings?.get() ?? null };
    },
    /** The account's fuel as the Resources plugin says it now (whole numbers of the billing token's smallest unit): for a walk that measures what a write costs. */
    fuelNow: () => (carry ? carry.ask(FUEL_APP, "fuel") : Promise.resolve(null)),
    /** The introducer: what is held for apps that are not open, which apps may reach the account while closed, and what the account's connection has cost so far. */
    get peer() {
        return { held: peer.held(), reach: apps.map((a) => a.app).filter((app) => mayReachClosed(grants(), app)), seen: peer.seen(), cost: peer.cost() ?? null };
    },
    /** The settings file read again now (as coming back to the page does). */
    syncSettings: () => syncSettings(),
    /** The settings file's bytes as the account's files keep them (hex: the vault's sealed bytes, nothing readable), or null: for a walk on a node that answers no reader without a session. */
    settingsFile: () => (carry ? carry.ask(DOCK_APP, "settings_read") : Promise.resolve(null)),
    /** How the account chose things to look ("dark", "auto", "light"), and the scheme that comes to on this device. */
    get appearance() {
        return preferences.current.appearance;
    },
    get scheme() {
        return preferences.scheme;
    },
    /** The welcome the account is in the middle of: who invited it and the step it stands at; null: none. */
    get welcome() {
        return desk.welcome ? { ...desk.welcome, step: welcomeStep() ?? null } : null;
    },
    /** An approval that was not asked for because the app is not installed, as the dock's bar says it; null: none. */
    get refused() {
        return refused ? { ...refused } : null;
    },
    get asking() {
        return asking ? { app: asking.app, request: asking.request, asker: asking.askerApp } : null;
    },
    get outside() {
        return outside ? { app: outside.app, origin: outside.origin } : wanted ? { app: wanted.app, origin: wanted.origin, waiting: true } : null;
    },
};

draw();
account.on("change", (now) => {
    start(now);
    // (The accounts to switch among became known, or changed: the panel that lists them is drawn again.)
    drawPanels();
});
void account.ready.then((answer) => {
    if (answer === undefined) return;
    start(answer);
    // Nobody is signed in to the dock, and the browser is signed in to the network: entered with no question.
    if (answer === null) account.enterQuietly();
});
