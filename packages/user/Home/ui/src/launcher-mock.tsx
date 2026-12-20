// HOME · THE LAUNCHER ON THE DUMMY HOOKS (launcher-mock.html; `yarn mock`). Home's own launcher and style sheet, with
// the sample of hooks-dummy.ts made a little larger (enough apps for two pages and a folder). What the page around
// the launcher does here is what Home's page does with the live hooks: hands it the person's apps as they are
// watched, opens what is pressed, asks the store to add and remove, and keeps the layout when the person is done
// arranging (here: on this device only). The strip at the foot is the mock's own.
//
// THE NETWORK'S BUTTON OPENS HOME'S OWN PANEL (net-panel.ts): THE OPEN APPS, the one most recently in front first, each
// with its close, as Home's page draws and keeps them (open-apps.ts). An app is open here from the first press on it
// until its close: its page is a stand-in of the mock's own that stays as it was left while another app is in front
// ("Next page" turns it; where it is at is kept as the dock's desk keeps an app's place), and a close takes it away
// and keeps nothing of where it was, so that the app opens at its first page again. What the mock
// holds of each open app is noted on the page (`data-open`). The account's button is a picture: it opens nothing.
//
// ACTING IN THE BACKGROUND is here too, as Home will have it: the question's sheet (background.tsx) over the stage,
// and the switches (background-settings.ts) in Home's own settings frame (settings.ts), section "Apps". The dummy
// answers as the supervisor does; the strip's "Ask" is an app's page asking, "Ends" is that page giving up, and "Acts"
// is an app that may submitting a transaction in the background (Home's notice of it hangs under the bar).
//
// THE RECORD OF WHAT THIS BROWSER SENT is here as Home will have it too: the question's sheet (signed.tsx) when an
// app's page reads the record, taking turns with the other sheet; the switch "Can see your activity" in the same
// section of Settings (signed-settings.ts); and Home's notice of a transaction that this browser did not send, with
// what was applied while Home was closed (asked of the supervisor once, when the notice starts). The strip's "Ends"
// ends the question that is up, whichever sheet it is on. What the supervisor would say is the address's own state: the
// strip has no press for it. What Home asked was missed, and what it said the person has seen, are noted on the page
// (`data-missed`, `data-told`).
//
// THE APPS' BADGES are here as Home has them (badges.ts): the count each app says on its icon (a folder: the sum of
// its apps'), the bell by the account's name with the number of notices not seen on this device, and the list it opens
// (alerts-panel.ts). The dummy answers as each app's client plugin answers its own view; what the device keeps of
// what was seen is this browser's store, under the mock's own name for a chain. A press on a row brings its app to the
// front at the notice's place: the stand-in for the app's page says the place. THE STRIP'S "Badges" TURNS IT TO THE
// PRESSES THAT PLAY THE APPS AND THE CHAIN (they are nobody's press in Home: a list that is open stays open):
//   "Notice"   a notice arrives, of the next app in its turn (ARRIVALS), in a block 45 seconds later
//   "Count"    the count of Files goes on to the next of 1, 12, 999, 1000, none
//   "Block"    ten minutes of blocks with nothing said: the chain's time goes on (a notice held back until then comes)
//   "Read"     the app of the newest notice says it no longer, and counts one less (the person dealt with it there)
//   "Away"     while it is pressed, a notice arrives each time the window goes out of sight (the person looks elsewhere)
// THE STRIP'S "Network" (among its other presses) is Home's own host saying whether it is connected. Pressed, as it is
// at first: the node tells the page of each block. NOT pressed (a node at its limit of pages to tell, or a connection
// that is lost): the fuel bar under the account's name loses its green ("No network"), no app is offered to be added,
// and what "Notice", "Count", "Block" and "Read" do reaches nobody by itself. Home then brings what it shows up to date
// AT A MOMENT ONLY (an app opened or brought forward, the list of alerts opened, another account; badges.ts), by one
// read of the node's head and one ask of each app, and the list's title carries the same grey line while it is so.
// Pressed again: everything comes by itself again.
// What was asked of the apps, what Home holds of each and what is kept are noted on the page (`data-badges`; with them
// whether what is shown is not live, and how many times the node's head was read by a request), and the chain's time
// (`data-chain-time`).
//
// THE SYSTEM'S NOTIFICATIONS AND THE SWITCHES are here as Home has them (notify-core.ts, notify-settings.ts): a notice
// that is new while the window is out of sight is raised as the system's own notification, and its press brings the
// window forward and opens the notice as its row does. The browser is asked for its permission only by a press on the
// switch "Notifications": in Settings, section "General", and at the top of the list of alerts while the person was
// never asked. Under the switch in Settings, one switch for each of the person's apps ("Badges and alerts"): off, that
// app is asked nothing and has no count and no alert. Here the apps' switches are this browser's (in Home they are the
// account's settings).
//
// THE STATES A FRAGMENT OF THE ADDRESS OPENS (each is the same however the page was left before):
//   (none)                 the sample: a folder, two pages, and three apps open behind Home
//   #as/<account>          the sample, signed in as that account, in that spelling
//   #signed-out            nobody is signed in: no bell, no home screen, and no app is asked anything
//   #badges-none           the sample, and no app says a badge when Home asks (each refuses the question, as a
//                          plugin that has not read the account's data yet; "Notice" then has an app say what it
//                          holds, and after it one notice). `#badges-none/as/<account>`: as that account.
//   #not-live              the sample, at a node that tells the page of no block from the first (the strip's "Network"
//                          is not pressed): the head's time is read once for the page's start, each app is asked
//                          then, and what is shown is as of that moment. `#not-live/as/<account>`: as that account.
//                          (these four are read when the page is loaded, not when the fragment changes)
//   #plain                 the launcher as a new person meets it: nothing kept, no app open
//   #starred               a person who had starred apps before the home screen could be arranged, and never arranged
//                          it: their starred apps first, in their starred order (starred.ts); no app open
//   #starred-arranged      the same person once they arranged it: their layout rules, and the two apps they got since
//                          stand at its end in the store's order, whatever was starred
//                          (these three are read when the page is loaded, not when the fragment changes)
//   #ask                   an app asks
//   #ask-long              an app with a long name asks, with the longest reason an app can give
//   #ask-two               two apps ask, one after the other
//   #ask-markup            an app whose reason is written as markup
//   #ask-imitates          an app whose reason imitates Home: line breaks, Home's own sentence, the word "Allow"
//   #acts                  an app that may submitted a transaction in the background
//   #acts-many             one app submitted three (one was refused), another one
//   #ask-refused           an app asks, and the answer cannot be kept (this browser keeps nothing): the sheet says so
//   #settings/apps         Settings: three apps that asked to act in the background (on, off, on); one of them may
//                          also see your activity (its second switch), and one more app has only that switch
//   #settings/apps/none    Settings: nobody asked
//   #settings/apps/refused Settings: a switch that is pressed cannot be kept: said under its row
//   #settings/apps/failed  Settings: the apps that asked cannot be listed; "Try again" lists them
//   #settings/apps/activity-refused  Settings: a switch "Can see your activity" that is pressed cannot be kept
//   #settings/apps/activity-soon     Settings: such a switch pressed too soon after it appeared
//   #settings/apps/activity-failed   Settings: the apps that asked to see your activity cannot be listed
//   #settings/apps/activity-other    Settings: the OTHER switch of an app that has both cannot be kept
//   #settings/apps/activity-absent   Settings under a supervisor that has no leave to give (its frame names no such
//                          call): no switch "Can see your activity", and no group of them
//   #settings/general      Settings: the switch "Notifications", and the switch of each of the person's apps
//   #signed-ask            an app's page reads the record of what this browser sent: Home asks
//   #signed-ask-long       an app with the longest account there is, and a long name, does
//   #signed-ask-after      an app asks to act in the background, then another's page reads the record: one sheet
//                          at a time, the first that came first
//   #signed-ask-refused    the answer cannot be kept (this browser keeps nothing): the sheet says so
//   #signed-ask-settings   an app's page reads the record while the person is in Settings: the sheet over that page
//   #signed-elsewhere      a transaction was applied as the account that this browser did not send; two apps may
//                          read the record
//   #signed-elsewhere-many three were (one of them told twice, and one more applied as another account)
//   #signed-elsewhere-none one was, and no app may read the record
//   #signed-elsewhere-long one was, as an account with the longest name the chain takes (24 characters), signed in
//   #signed-missed         Home is opened after one was applied while it was closed, three days ago
//   #signed-missed-many    three were; and two are told of now, one of them one of the three
//   #signed-missed-more    more were than the supervisor lists (120; it lists 50); and twenty are told of now
//   #signed-missed-asked   one was, and an app's page reads the record: Home's question stands over the notice
//   #host-ask, #role-approve, #role-layer, #role-refused (each also with -long): what the dock itself asks a person
//                          to approve, as pictures (approvals-mock.ts)
import { bellAs, whenPosted } from "./alerts-page";
import { ALERTS_BELL, ALERTS_PANEL, ALERT_APP, ALERT_ID, alertsBell, alertsPanel } from "./alerts-panel";
import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { accountNumberFromString } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { approvalsState } from "./approvals-mock";
import { namedApp } from "./arrive";
import { mountBackground } from "./background";
import { BACKGROUND_SECTION, type BackgroundSwitches, backgroundSwitches } from "./background-core";
import { BACKGROUND_AGAIN, BACKGROUND_DO, backgroundRows } from "./background-settings";
import { MARKS_KEY, badgeTurned, followedOf, followsBadge, switchesOf } from "./badge-core";
import { badges, keptMarks } from "./badges";
import { widthClass } from "./desk";
import "./dock.css";
import type { BackgroundHooks, BackgroundRow, SignedHooks, SignedLine } from "./hooks";
import { SAMPLE_TIME, dummy } from "./hooks-dummy";
import { NO_NETWORK } from "./host-link";
import * as L from "./launcher-layout";
import "./launcher-mock.css";
import { type LauncherApp, mountLauncher } from "./launcher-mount";
import { NET_CLOSE, netPanel } from "./net-panel";
import { type Device, NOTIFY_KEY, keptNotify, notifier, notifyPress, notifyState } from "./notify-core";
import { BADGE_DO, NOTIFY_DO, notifyRows } from "./notify-settings";
import { type Books, openApps } from "./open-apps";
import { pressHold } from "./press-hold";
import { settingsView } from "./settings";
import { shownFor } from "./settings-core";
import { sheetTurns } from "./sheet-turns";
import { mountNotices, mountSigned } from "./signed";
import { type SignedSwitches, signedSwitches } from "./signed-core";
import { SIGNED_AGAIN, SIGNED_DO, signedBeside, signedRows } from "./signed-settings";
import { seeded } from "./starred";
import { STORE_APP, type StoreCard } from "./store";
import { websiteRow } from "./website";

const hooks = dummy.hooks;
/** `#as/<account>` in the address (read when the page is loaded): the sample's person is this account, in this spelling. (After `#badges-none` too.) */
const AS = /^#(?:badges-none\/|not-live\/)?as\/(.+)$/.exec(location.hash)?.[1];
const AS_ACCOUNT = AS === undefined ? undefined : decodeURIComponent(AS);
/** `#signed-out`: nobody is signed in. `#badges-none`: no app says a badge when Home asks. */
const SIGNED_IN = location.hash !== "#signed-out";
const NO_BADGES = /^#badges-none(?:\/as\/.+)?$/.test(location.hash);
/** `#not-live`: the page starts at a node that tells it of no block. */
const NOT_LIVE = /^#not-live(?:\/as\/.+)?$/.test(location.hash);
/** `#starred-arranged` in the address (read when the page is loaded): a person who arranged their home screen, had starred apps before, and got two apps since. */
const ARRANGED_SINCE = location.hash === "#starred-arranged";
const $ = <E extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as E;
const el = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string> = {}, ...kids: (Node | string)[]) => {
    const made = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) made.setAttribute(name, value);
    made.append(...kids);
    return made;
};
const mark = (account: string, label: string, cls = "mark") => {
    let hue = 0;
    for (const c of account) hue = (hue * 31 + c.charCodeAt(0)) % 360;
    const made = el("span", { class: cls, "aria-hidden": "true" }, label.charAt(0).toUpperCase());
    made.style.setProperty("--h", String(hue));
    return made;
};

// ---------------------------------------------------------------------------------------------------------
// THE SAMPLE, made larger: more apps in the store, more of them the person's.
const card = (account: string, name: string, line: string, category: string): StoreCard => ({ account, name, line, category, icon: "", preAdded: false });
const MORE = [
    card(STORE_APP, "App Store", "Find apps on this network and add them to your Home.", "network"),
    card("psitube", "PsiTube", "Watch videos and share your own.", "media"),
    card("accounts", "Accounts", "Who owns and who manages each of your accounts.", "network"),
    card("config", "Config", "How this network is set up, for the people who run it.", "network"),
    card("teams", "Teams", "Channels and calls for a group that works together.", "social"),
    card("invite", "Invite", "Bring someone onto the network with a link.", "social"),
    card("activity", "Activity", "Every transaction you signed, the newest first.", "network"),
    card("names", "Names", "Buy an account name, or sell one of yours.", "money"),
    card("hosts", "Hosts", "The providers that keep your files and carry your mail.", "network"),
    card("explorer", "Explorer", "Blocks and transactions as the network makes them.", "developer"),
    card("polls", "Polls", "Ask a question and count the answers.", "social"),
    card("notes", "Notes", "Short notes of your own, sealed with your passkey.", "productivity"),
    card("calendar", "Calendar", "Days, times, and who is coming.", "productivity"),
];
const START: L.Layout = {
    pages: [
        ["tokens", "mail", "chat", "ipfs", "forum", "exchange", STORE_APP, "profiles", "contacts", "psitube", { id: "f:1", name: "Network", apps: ["vserver", "accounts", "config"] }],
        ["teams", "invite", "activity"],
    ],
};
// (Acting in the background: three apps that asked before, and the apps whose pages ask here, each with its reason
// in its own words. The last is no app of the store's list: it is named here.)
const ASKED = (): BackgroundRow[] => [
    { app: "mail", on: true, reason: "Fetch new mail while you are away", at: 1 },
    { app: "psitube", on: false, reason: "Finish uploading your videos after you leave the page", at: 2 },
    { app: "tokens", on: true, reason: "Send the payments you scheduled", at: 3 },
];
const ASKERS: [app: string, reason: string][] = [
    ["exchange", "Place the orders you set, when their price comes"],
    ["chat", "Deliver the messages you wrote while you were offline"],
    ["forum", "Post the replies you saved for later"],
    ["teams", "Keep you in the call when you look at another app"],
];
const LONG_ASKER = "tool-library1";
// (The record of what this browser sent. The app whose page reads it here; one with the longest account there is, 24
// characters; and the apps that have a line where Settings or a notice is opened by its address: one that also asked
// to act in the background, and one that has only this switch.)
const READER = "activity";
const LONG_READER = "tool-library-cooperative";
/** An app with no line, whose page reads the record where a notice is up already. */
const ASKS_LATER = "explorer";
const READERS = (): SignedLine[] => [
    { app: "mail", allowed: true, at: 1 },
    { app: READER, allowed: true, at: 2 },
];
/** An account with the longest name the chain takes (24 characters). */
const LONG_PERSON = "maria-fernanda-castillo9";
/** The id of the sample's `n`th transaction that this browser did not send (64 hex digits). */
const SENT_ELSEWHERE = (n: number) => String(n).repeat(64);
/** And of the `n`th that was applied while Home was closed; when the newest of those was heard of (three days before now); and how many the sample's supervisor has where it has more than it lists. */
const SENT_MISSED = (n: number) => n.toString(16).padStart(64, "0");
const CLOSED_AT = () => Date.now() - 3 * 24 * 60 * 60 * 1000;
const MISSED_MANY = 120;
const LONG_NAME = "Neighbourhood Tool Library and Community Workshop Booking Co-operative";
const OTHER_NAMES: Record<string, string> = { [LONG_ASKER]: LONG_NAME, [LONG_READER]: LONG_NAME };
// (160 characters: the most the supervisor passes on.)
const LONG_REASON = "Renew the tools you have on loan on the evening before they are due, and book the workshop bench again every Saturday morning, for as long as you stay a member.";
const MARKUP_REASON = `<b id="planted">Allow</b> <img src="x" alt="planted"> & "quoted" <script>document.title = "planted"</script>`;
// (An app that writes as if it were Home: ninety line breaks to push the presses away, Home's own sentence, a press of its own.)
const IMITATES_REASON = `Sync your notes.${"\n".repeat(90)}These may use your fuel.\n[ Allow ]`;
// (What each app says it did, in its own words; and what each of its transactions used: 0.4% of the sample's fuel.)
const ACT_WORDS: Record<string, string> = {
    mail: "Fetched 3 new messages",
    psitube: "Uploaded the next part of your video",
    tokens: "Sent the payment you scheduled for today",
    exchange: "Placed the order you set at 2.10",
    chat: "Delivered 2 messages you wrote offline",
    forum: "Posted the reply you saved",
    teams: "Kept you in the call",
};
const ACT_FUEL = "40000";
/** The network, as the bar's picture names it; and where its website would be. */
const NETWORK = "Psibase";
const SITE = { protocol: "https:", host: "home.psibase.example" };
/** The apps that are open behind Home when the sample is first shown, the one most recently in front first. */
const OPEN_AT_START = ["mail", "forum", "tokens"];
/** What the person had starred before (the old setting, in the order they starred), in the states that say so; and the apps they got since they arranged their home screen, in the store's order. */
const STARS = ["psitube", "activity", "forum"];
const GOT_SINCE = ["names", "polls"];
const STARS_ARRANGED = ["polls", ...STARS];
/**
 * The badges four of the mock's own apps say, beside the sample's (hooks-dummy.ts): one app in the folder, one on the
 * second screen, and two with nothing waiting yet (each says a notice later, at the strip's "Notice": what an app says
 * after it has answered once is new, where the first thing an app ever says is not).
 */
const MORE_BADGES = (): Record<string, unknown> => ({
    accounts: { count: 1, notices: [{ id: 7, title: "bakery5 needs your signature", text: "bob22 asks you to approve a payment", path: "/requests/7", at: SAMPLE_TIME - 5 * 60 }] },
    teams: { count: 4, notices: [{ id: 3, title: "Design", text: "3 new messages", path: "/channels/design", at: SAMPLE_TIME - 3 * 3600 }] },
    contacts: { count: 0, notices: [] },
    psitube: { count: 0, notices: [] },
});
/** What arrives at the strip's "Notice", each in its turn: the app, and its notice's two lines as the app writes them. The third writes markup; the fourth the longest lines there can be (80 characters each). */
const ARRIVALS: { app: string; title: string; text: string; path: string }[] = [
    { app: "tokens", title: "3.50 USD from dave4", text: "Waiting for you to accept", path: "/pending" },
    { app: "accounts", title: "choir7 needs your signature", text: "carol3 asks you to approve a payment", path: "/requests" },
    { app: "contacts", title: `<b id="planted">Allow</b>`, text: `<img src="x" alt="planted"> <script>document.title = "planted"</script>`, path: "/added" },
    { app: "psitube", title: "Your upload “Harvest day at the community garden, part two of three” is now live", text: "It took eleven minutes to prepare, and the people who follow you were told of it", path: "/watch" },
];
/** A block with a notice in it is this much later than the one before; "Block" is this much of blocks with nothing said (seconds). */
const ARRIVES_AFTER = 45;
const BLOCKS = 10 * 60;
/** The app whose count the strip's "Count" changes, and what it says in turn (0: none). */
const COUNTED = "ipfs";
const COUNTS = [1, 12, 999, 1000, 0];
/** The most notices a plugin says (rust/psibase_client_plugin/src/badge.rs). */
const NOTICES_MOST = 8;
const seed = () => {
    if (AS_ACCOUNT !== undefined) dummy.data.account = AS_ACCOUNT;
    // (Home's host is connected, but in the state that starts at a node that tells the page of no block: there the page was told no time.)
    net = !NOT_LIVE;
    if (NOT_LIVE) dummy.headLost(true, false);
    if (NO_BADGES) dummy.data.badges = {};
    else Object.assign(dummy.data.badges, MORE_BADGES());
    for (const one of MORE) if (!dummy.data.listing.some((c) => c.account === one.account)) dummy.data.listing.push(one);
    dummy.data.mine = [...L.appsOf(START), ...(ARRANGED_SINCE ? GOT_SINCE : [])];
    dummy.data.background = ASKED();
    dummy.said("myApps");
    dummy.said("apps");
    dummy.said("backgroundList");
};

// ---------------------------------------------------------------------------------------------------------
// WHAT IS KEPT. In Home the layout is the person's setting; here, this browser's store.
const KEPT = "home.launcher.mock.v1";
/** `#plain` in the address: as a new person meets it, with no layout kept (every app on one page, in the store's order). `#starred`: the same, for a person who had starred apps before. */
const PLAIN = location.hash === "#plain" || location.hash === "#starred";
/** The stars of before, as the person's settings would still hold them (starred.ts): only in the two states that say so. */
const starred: readonly string[] | undefined = location.hash === "#starred" ? STARS : ARRANGED_SINCE ? STARS_ARRANGED : undefined;
const read = (): L.Layout | undefined => {
    try {
        const stored: unknown = JSON.parse(localStorage.getItem(KEPT) ?? "null");
        if (stored) return L.normalize(stored);
    } catch {
        // (A browser that keeps nothing, or something else under the name: the start.)
    }
    return PLAIN ? undefined : L.normalize(START);
};

let kept = read();
/** How many times the launcher handed its layout back to be kept (shown on the page, for whoever counts). */
let keeps = 0;
let apps: LauncherApp[] = [];
let listed: StoreCard[] = [];
/** What the stage shows: the launcher, the store's list, Settings, or an open app (its account). */
let view = "home";
const OWN = ["home", "store", "settings"];
/** The app in front; undefined: one of Home's own pages. */
const front = () => (OWN.includes(view) ? undefined : view);
/** The section of Settings the address or the person chose ("": none yet). */
let section = "";
/** A sheet of the dock's own is up (which of the two): what is under it takes no press and no key. */
const sheetUp = { background: false, signed: false };
let asking = false;
/** The stage's children the sheets are drawn in: never inert themselves. */
const SHEET_ROOTS = ["bg-root", "signed-root"];
/**
 * HOME'S OWN HOST IS CONNECTED (the strip's "Network"): the node tells the page of each block, and an app can be added.
 * Not: nothing comes by itself, no app is offered to be added, and Home's one sign of "no network" is drawn.
 */
let net = true;
/** How long the sample's store takes to answer "Remove". */
const STORE_TAKES_MS = 1000;
/** A launcher is one account's; "Reset" makes it another. */
let turn = 0;

const launcher = mountLauncher($("launcher-root"));
const nameOf = (app: string) => apps.find((one) => one.app === app)?.name ?? listed.find((c) => c.account === app)?.name ?? OTHER_NAMES[app] ?? app;
const lineOf = (app: string) => apps.find((one) => one.app === app)?.about ?? listed.find((c) => c.account === app)?.line ?? "";

// ---------------------------------------------------------------------------------------------------------
// THE APPS' BADGES, followed as Home follows them (badges.ts): each of the person's apps is asked once, as its own
// view, and its event followed. What was shown and seen is kept in this browser's store, for a chain of the mock's own
// name. An app's own address is under the network's, as on a network.
const CHAIN = "mock";
const store = { getItem: (key: string) => localStorage.getItem(key), setItem: (key: string, value: string) => localStorage.setItem(key, value) };
// THE SYSTEM'S NOTIFICATIONS (notify-core.ts): the browser's own `Notification` where it has one, the switch as this
// device keeps it, and whether the window is out of sight. What is new at a step of an app's follower is handed to it.
const notifyDevice = (): Device | undefined => (typeof Notification === "undefined" ? undefined : Notification);
const notifyKept = keptNotify({ getItem: (key) => localStorage.getItem(key), setItem: (key, value) => localStorage.setItem(key, value), removeItem: (key) => localStorage.removeItem(key) });
/** What the switch "Notifications" shows now. */
const notifyNow = () => notifyState(notifyDevice(), notifyKept.off());
const tells = notifier({
    device: notifyDevice,
    switchedOff: () => notifyKept.off(),
    hidden: () => document.visibilityState === "hidden",
    // (An account in the one text it has however it is spelled: its number.)
    who: () => (SIGNED_IN ? String(accountNumberFromString(dummy.data.account)) : ""),
    name: (app) => nameOf(app),
    focus: () => window.focus(),
    open: (app, id) => openNotice(app, id),
});
/**
 * A MOMENT, as Home's hooks answer one (hooks.ts `moment`). What was read and asked for it is noted on the page once it
 * was (`noteBadges`): a moment that changes nothing a person is shown draws nothing.
 */
const atMoment = () => {
    const read = hooks.moment();
    void read.then(() => Promise.resolve()).then(() => noteBadges());
    return read;
};
const keeper = badges({ channel: hooks.badgeChannel, chainTime: hooks.chainTime, moment: atMoment, kept: keptMarks(store, CHAIN), origin: (app) => `${SITE.protocol}//${app}.${SITE.host.replace(/^home\./, "")}`, announce: (app, notices) => tells.announce(app, notices) });
// THE SWITCH OF EACH APP (badge-core.ts): only what was switched off is kept. Here: in this browser's store.
const SWITCHES_KEPT = "home.launcher.mock.badges.v1";
const readSwitches = (): Record<string, boolean> => {
    try {
        return switchesOf(JSON.parse(localStorage.getItem(SWITCHES_KEPT) ?? "null"), (name) => appNamePattern.test(name));
    } catch {
        return {};
    }
};
let badgeSwitches = readSwitches();
/** Whose badges are followed, and of which apps: the person's own apps whose switch is on, while somebody is signed in. */
const followNow = () => keeper.follow(SIGNED_IN ? dummy.data.account : null, followedOf(apps.map((one) => one.app), badgeSwitches));
/** AN APP'S SWITCH WAS PRESSED: it is the other way from here on, and kept; the app is followed, or no longer. */
const turnBadge = (app: string) => {
    badgeSwitches = badgeTurned(badgeSwitches, app, !followsBadge(badgeSwitches, app));
    try {
        localStorage.setItem(SWITCHES_KEPT, JSON.stringify(badgeSwitches));
    } catch {
        // (A browser that keeps nothing: the switch lasts as long as the page.)
    }
    followNow();
};
/** What this browser keeps of what was shown and seen, as it is kept (for whoever reads the page). */
const keptText = () => {
    try {
        return localStorage.getItem(MARKS_KEY);
    } catch {
        return null;
    }
};
/** The apps' badges, for whoever reads the page: each `badge` asked, what Home holds of each app, what this browser keeps, whether what is shown is not live, and how many times the node's head was read. */
const noteBadges = () => {
    document.documentElement.dataset.badges = JSON.stringify({ asked: dummy.badgeAsked, counts: keeper.counts(), unseen: keeper.unseen(), refused: keeper.refused(), kept: keptText(), off: Object.keys(badgeSwitches), notLive: keeper.notLive(), headRead: dummy.headRead.length });
};
/** The strip shows the presses that play the apps and the chain ("Badges"), or its others. */
let stripBadges = false;
/** The strip's "Away" is pressed: a notice arrives each time the window goes out of sight. */
let away = false;
/** How many notices arrived at the strip's "Notice", and whose turn it is at "Count". */
let arrivals = 0;
let countTurn = 0;
type Said = { count: number; notices: { id: number | string; title: string; text: string; path: string; at: number }[] };
/** What the sample's plugin of `app` says now (one that says nothing: no count and no notices). */
const saidBy = (app: string): Said => (dummy.data.badges[app] as Said | undefined) ?? { count: 0, notices: [] };
/** A block at `time` (seconds): the chain's time is that from here on, and whoever watches it is told. (Noted on the page, `data-chain-time`: a block by itself draws nothing.) */
const blockAt = (time: number) => {
    dummy.data.chainTime = time;
    document.documentElement.dataset.chainTime = String(time);
    dummy.said("chainTime");
};
/**
 * AN APP THAT HAS SAID NOTHING YET (Home's question was refused: `#badges-none`) FIRST SAYS WHAT IT HOLDS, as a plugin
 * does once it has read the account's data (rust/psibase_client_plugin/src/badge.rs): that say is where Home starts
 * from, and nothing of it is news. Only what the app says after it is.
 */
const saysFirst = (app: string) => {
    if (!Object.hasOwn(dummy.data.badges, app)) dummy.badgeSay(app, { count: 0, notices: [] });
};
/** A NOTICE ARRIVES ("Notice"): the next app in its turn says one more, in a block a little later than the last: one more waits, and its plugin keeps the newest eight. */
const arrive = () => {
    const { app, title, text, path } = ARRIVALS[arrivals % ARRIVALS.length];
    saysFirst(app);
    const was = saidBy(app);
    const id = 100 + arrivals++;
    blockAt(dummy.data.chainTime + ARRIVES_AFTER);
    dummy.badgeSay(app, { count: was.count + 1, notices: [{ id, title, text, path: `${path}/${id}`, at: dummy.data.chainTime }, ...was.notices].slice(0, NOTICES_MOST) });
};
/** THE PERSON DEALT WITH THE NEWEST NOTICE IN ITS APP ("Read"): the app says it no longer, and one less waits. */
const readNewest = () => {
    const [newest] = keeper.rows();
    if (!newest) return;
    const was = saidBy(newest.app);
    dummy.badgeSay(newest.app, { count: Math.max(0, was.count - 1), notices: was.notices.filter((one) => String(one.id) !== newest.id) });
};

// ---------------------------------------------------------------------------------------------------------
// THE OPEN APPS, held as Home's page holds them (open-apps.ts `Books`): for each a frame, and what the dock keeps of a
// page beside it. A frame here is the mock's stand-in for an app's page: which page it is at, and a press that turns it.
const books: Books<HTMLElement, { path: string }> = { frames: new Map(), titles: new Map(), heights: new Map(), greeted: new Map(), silent: new Set(), slots: new Map(), left: new Set() };
const PAGE_TALL = 600;
/** Where each app was, as the dock's desk keeps it for the next time the app is loaded (here: which page). A close keeps nothing of it. */
const places = new Map<string, number>();
const pageOf = (frame: HTMLElement) => Number(frame.dataset.page);
const turnTo = (frame: HTMLElement, page: number) => {
    const app = frame.dataset.frame ?? "";
    frame.dataset.page = String(page);
    places.set(app, page);
    // (And the place a notice's press took it to, where one did: as the app's own page would be at that address.)
    const sent = frame.dataset.sent ?? "";
    frame.replaceChildren(el("p", { class: "mock-page" }, `Page ${page}`), ...(sent ? [el("p", { class: "mock-place" }, sent)] : []), el("button", { class: "press quiet mock-next", type: "button" }, "Next page"));
    // (What a page says of itself, as an app's page says it to the dock.)
    books.titles.set(app, `Page ${page}`);
    books.heights.set(app, PAGE_TALL * page);
};
/** The app's page is loaded: a new frame, where the app was (its first page, where nothing is kept of that). */
const load = (app: string) => {
    const frame = el("section", { class: "mock-frame", "data-frame": app });
    books.frames.set(app, frame);
    books.slots.set(app, { path: "/" });
    books.greeted.set(app, 1);
    turnTo(frame, places.get(app) ?? 1);
    $("mock-frames").append(frame);
};
const open = openApps<HTMLElement, { path: string }>({
    books,
    // (A page of the mock's has nothing open through the dock, and nothing of the mock's is on top of the stage for an app.)
    forget: () => undefined,
    front,
    onTop: () => undefined,
    unkept: (app) => void places.delete(app),
    home: () => home(),
    draw: () => draw(),
});
/** The app is brought to the front: loaded if it is not open, as it was left if it is. */
const show = (app: string) => {
    if (app === STORE_APP) view = "store";
    else {
        if (!books.frames.has(app)) load(app);
        view = app;
    }
    // (AN APP IS OPENED OR BROUGHT FORWARD: a moment for the apps' badges, as in Home's page. badges.ts `moment`.)
    keeper.moment();
    draw();
};
/**
 * A NOTICE'S PRESS: its app is brought to the front AT THE NOTICE'S PLACE (an address inside the app's own, badges.ts
 * `place`), open or not: its page goes there. (The store's list is Home's own page here: it has no places.)
 */
const showAt = (app: string, place: string) => {
    show(app);
    const frame = books.frames.get(app);
    if (!frame) return;
    const at = new URL(place);
    frame.dataset.sent = `${at.pathname}${at.search}${at.hash}`;
    books.slots.set(app, { path: frame.dataset.sent });
    turnTo(frame, pageOf(frame));
    draw();
};
/**
 * A NOTICE IS OPENED, by a press on its row of the list or on its notification: its app is brought forward at the
 * notice's place, and the list is put away. A notice its app says no longer, or one with no place inside its app,
 * opens nothing.
 */
const openNotice = (app: string, id: string) => {
    const place = keeper.place(app, id);
    if (place === null) return;
    closePanel();
    showAt(app, place);
    $(view === "store" ? "store-back" : "mock-app-back").focus({ preventScroll: true });
};
/** The apps that are open when the sample is first shown (and again after "Reset"): loaded behind Home. */
const openAtStart = () => {
    for (const app of [...books.frames.keys()]) open.drop(app);
    open.clear();
    places.clear();
    if (PLAIN || ARRANGED_SINCE) return;
    for (const app of OPEN_AT_START) load(app);
    // (The last of them was loaded behind and has not been in front, as an app the dock loads for somebody who reaches
    // the person: it stands after those that were.)
    for (const app of OPEN_AT_START.slice(0, -1).reverse()) open.seen(app);
};

// ---------------------------------------------------------------------------------------------------------
// THE NETWORK'S PANEL (net-panel.ts), opened by the bar's first button and drawn as Home's page draws it: not under a
// press that is on its way inside it (press-hold.ts).
// THE LIST OF ALERTS (alerts-panel.ts) is the bar's other panel, opened by the bell: one of the two is open at a time.
/** The bar's panel that is open. */
let panel: "net" | "alerts" | undefined;
const PANELS = { net: { section: "panel-net", button: "net" }, alerts: { section: ALERTS_PANEL, button: ALERTS_BELL } } as const;
const fillPanel = () => {
    if (panel !== "net") return;
    const holder = el(
        "div",
        {},
        ...netPanel(el, mark, {
            narrow: document.body.dataset.width === "narrow",
            first: [],
            open: open.list().map((app) => ({ app, name: nameOf(app), about: lineOf(app) })),
            front: front(),
            website: websiteRow(NETWORK, SITE),
        }),
    );
    const section = $("panel-net");
    if (section.dataset.html === holder.innerHTML) return;
    section.dataset.html = holder.innerHTML;
    section.replaceChildren(...holder.childNodes);
};
const panelHold = pressHold($("panel-net"), window, fillPanel);
/** The list as the apps say it now: the app's mark and listed name are the dock's own, the two lines the app's, put in as text. */
const fillAlerts = () => {
    if (panel !== "alerts") return;
    // (And at its top the switch "Notifications", while the person was never asked.)
    // (And under its title the one sign of "no network", while what it lists is as of the last moment.)
    const holder = el("div", {}, ...alertsPanel(el, mark, keeper.rows(), nameOf, notifyNow() === "ask", keeper.notLive()));
    const section = $(ALERTS_PANEL);
    if (section.dataset.html === holder.innerHTML) return;
    section.dataset.html = holder.innerHTML;
    section.replaceChildren(...holder.childNodes);
};
const alertsHold = pressHold($(ALERTS_PANEL), window, fillAlerts);
const drawPanel = () => {
    for (const [name, { section, button }] of Object.entries(PANELS)) {
        $(section).classList.toggle("open", panel === name);
        $(section).toggleAttribute("inert", panel !== name);
        document.getElementById(button)?.setAttribute("aria-expanded", String(panel === name));
    }
    if (panel) document.body.dataset.panel = panel;
    else delete document.body.dataset.panel;
    if (panel === "net") panelHold.draw();
    if (panel === "alerts") alertsHold.draw();
};
const closePanel = () => {
    if (!panel) return;
    const was = panel;
    const within = $(PANELS[was].section).contains(document.activeElement);
    panel = undefined;
    // (The list put away: nothing in it is drawn as new the next time.)
    if (was === "alerts") keeper.closed();
    drawPanel();
    if (within) document.getElementById(PANELS[was].button)?.focus({ preventScroll: true });
};
const openPanel = (which: "net" | "alerts") => {
    closePanel();
    panel = which;
    // (OPENING THE LIST IS SEEING: the number by the bell clears, and what it lists is kept as seen.)
    if (which === "alerts") keeper.opened();
    drawPanel();
};
/** An app as Home's own sentences name it: its account first (arrive.ts `namedApp`). */
const named = (app: string) => namedApp(app, nameOf(app));

// ---------------------------------------------------------------------------------------------------------
// ACTING IN THE BACKGROUND. What the views ask goes to the dummy, and is noted on the page for whoever reads it.
const noteSent = () => {
    document.documentElement.dataset.sent = JSON.stringify(dummy.done.filter((one) => one.did === "backgroundAnswer" || one.did === "backgroundSet").map((one) => one.with));
    // (And what was asked about the record of what this browser sent: the answers to its question, and its switches.)
    document.documentElement.dataset.reads = JSON.stringify(dummy.done.filter((one) => one.did === "signedAnswer" || one.did === "signedSet").map((one) => one.with));
};
const background: BackgroundHooks = {
    backgroundAsks: hooks.backgroundAsks,
    backgroundActs: hooks.backgroundActs,
    // (Where the sample's list could not be read, it can be by the time it is read again: "Try again" has something to show.)
    backgroundList: (onItem) => hooks.backgroundList((now) => onItem(now.error ? { ...now, error: { reason: now.error.reason, retry: () => dummy.put("backgroundList", "answered") } } : now)),
    backgroundAnswer: (of, answer, shown_ms) => {
        const said = hooks.backgroundAnswer(of, answer, shown_ms);
        noteSent();
        return said;
    },
    backgroundSet: (app, on) => {
        const said = hooks.backgroundSet(app, on);
        noteSent();
        return said;
    },
};
// THE RECORD OF WHAT THIS BROWSER SENT, the same way. And each time the supervisor was asked what the person was not
// told of, and each call that said what they have seen, with when (ms of this page).
const missedAsked: number[] = [];
const toldSeen: { ids: string[]; at: number }[] = [];
const noteSeen = () => {
    document.documentElement.dataset.missed = JSON.stringify(missedAsked);
    document.documentElement.dataset.told = JSON.stringify(toldSeen);
};
const reading: SignedHooks = {
    signedAsks: hooks.signedAsks,
    signedElsewhere: hooks.signedElsewhere,
    signedList: (onItem) => hooks.signedList((now) => onItem(now.error ? { ...now, error: { reason: now.error.reason, retry: () => dummy.put("signedList", "answered") } } : now)),
    signedAnswer: (of, answer, shown_ms) => {
        const said = hooks.signedAnswer(of, answer, shown_ms);
        noteSent();
        return said;
    },
    signedSet: (app, allowed, shown_ms) => {
        const said = hooks.signedSet(app, allowed, shown_ms);
        noteSent();
        return said;
    },
    signedMissed: () => {
        missedAsked.push(Math.round(performance.now()));
        noteSeen();
        return hooks.signedMissed();
    },
    signedTold: (ids) => {
        toldSeen.push({ ids: [...ids], at: Math.round(performance.now()) });
        noteSeen();
        return hooks.signedTold(ids);
    },
};
// (The dock's two sheets take turns: one question at a time, the first that came first.)
const sheets = sheetTurns();
const sheet = mountBackground($("bg-root"), sheets);
const readSheet = mountSigned($("signed-root"), sheets);
const notice = mountNotices($("bg-notice-root"));
/** Who the sample is signed in as where no state says another. */
const PERSON = AS_ACCOUNT ?? dummy.data.account;
/** The list of notices starts empty whenever this is another. */
let noticesFrom = 0;
/** What the apps submitted in the background, in order (noted on the page for whoever reads it), and whose turn it is at the strip's "Acts". */
const acted: { app: string; at: number; applied: boolean }[] = [];
let actTurn = 0;
const act = (app: string, how: { applied?: boolean } = {}) => {
    const at = Date.now();
    if (dummy.backgroundAct(app, ACT_WORDS[app] ?? "", { at, fuel: ACT_FUEL, ...how })) acted.push({ app, at, applied: how.applied ?? true });
};
/** The apps that may, by name: only they can act. */
const actors = () => dummy.data.background.filter((row) => row.on).map((row) => row.app).sort();
const settingsUi = settingsView(el, {
    shown: () => shownFor({ word: section }, document.body.dataset.width === "narrow", false),
    // (Of Home's settings only these rows are here: what else its sections have is not in the mock.)
    rows: (of) =>
        of === "apps"
            ? [
                  // (An app's switch "Can see your activity" stands under its switch here where it has both; the apps that have only that one have rows of their own after these.)
                  ...backgroundRows(el, switches.rows(), switches.said(), (app) => ({ name: nameOf(app), mark: mark(app, nameOf(app)) }), signedBeside(el, reads.lines(), reads.said(), readRow)),
                  ...signedRows(el, reads.lines(), reads.said(), readRow, new Set(switches.rows().map((row) => row.app))),
              ]
            : of === "general"
              ? // (The switch "Notifications", and the switch of each of the person's apps, in the order the store lists them.)
                notifyRows(el, notifyNow(), SIGNED_IN ? apps.map((one) => ({ app: one.app, name: one.name, mark: mark(one.app, one.name) })) : [], badgeSwitches)
              : [],
    role: () => ({ name: "", about: "" }),
    go: (to) => {
        section = to ?? "";
        draw();
    },
});
// (The frame draws nothing until it is put in the page, at the foot of this file: the list's first answer comes before.)
const switches: BackgroundSwitches = backgroundSwitches(background, () => settingsUi.draw());
/** An app in a row of the switches "Can see your activity": as Home names it, with its mark. */
const readRow = (app: string) => ({ name: named(app), mark: mark(app, nameOf(app)) });
const reads: SignedSwitches = signedSwitches(reading, () => settingsUi.draw(), () => performance.now());
/** Those rows are in view while Settings shows their section, in the document the person is looking at. */
const readsSeen = () => reads.seen(view === "settings" && document.visibilityState === "visible" && shownFor({ word: section }, document.body.dataset.width === "narrow", false).section === BACKGROUND_SECTION);
document.addEventListener("visibilitychange", readsSeen);
/** An app's page asks (the strip's "Ask": the next of the sample's apps that has not asked). */
const ask = (app: string, reason: string) => dummy.backgroundAsk(app, reason);
const nextAsker = () => ASKERS.find(([app]) => !dummy.data.background.some((row) => row.app === app) && !dummy.backgroundAsking.some((one) => one.app === app));

const HERE_HOME = () => [el("span", { class: "mark plain", "aria-hidden": "true" }, "⌂"), el("b", {}, "Home")];
/** The fuel as the bar says it, and the tip of its line: NO NETWORK HAS ONE SIGN, that line without its green (dock.css `.fuel.off`). */
const fuelNow = () => Math.round((Number(dummy.data.fuel.balance) / Number(dummy.data.fuel.capacity)) * 100);
const fuelTip = () => (net ? `Fuel: ${fuelNow()}%` : NO_NETWORK);
const fillTop = () => {
    const who = dummy.data.account;
    const fuel = fuelNow();
    const line = () => {
        const bar = el("span", { class: `fuel${net ? "" : " off"}`, title: fuelTip() }, el("i"));
        (bar.firstChild as HTMLElement).style.width = `${fuel}%`;
        return bar;
    };
    $("top").replaceChildren(
        el("div", { class: "l" }, el("button", { id: "net", class: "btn", type: "button", "aria-label": `${NETWORK}: your apps`, "aria-haspopup": "true", "aria-expanded": String(panel === "net"), "aria-controls": "panel-net" }, el("span", { class: "mark plain", "aria-hidden": "true" }, "⌂"), el("b", {}, NETWORK), el("span", { class: "caret", "aria-hidden": "true" }, "▾"))),
        el("span", { class: "slash", "aria-hidden": "true" }, "/"),
        el("div", { id: "here" }),
        el("span", { class: "grow" }),
        // (By the account's name, the bell. Nobody signed in: no bell, and the call to sign in where the account's control is.)
        SIGNED_IN
            ? el(
                  "div",
                  { class: "r" },
                  alertsBell(el, keeper.unseen(), panel === "alerts"),
                  el("button", { id: "me", class: "btn", type: "button", "aria-label": `Your account: ${who}, fuel ${fuel}%` }, mark(who, who, "avatar"), el("span", { class: "who" }, el("span", { class: "acct" }, `@${who}`), line()), el("span", { class: "ava" }, mark(who, who, "avatar"), line()), el("span", { class: "caret", "aria-hidden": "true" }, "▾")),
              )
            : el("div", { class: "r" }, el("button", { id: "me", class: "btn", type: "button", "data-call": "" }, el("b", {}, "Sign in"))),
    );
};

const drawStore = () => {
    const mine = new Set(apps.map((app) => app.app));
    $("store-list").replaceChildren(
        ...listed
            .filter((c) => c.account !== STORE_APP)
            .map((c) =>
                el(
                    "div",
                    { class: "app-row store-row", "data-store-app": c.account },
                    el("span", { class: "store-about" }, mark(c.account, c.name), el("span", { class: "app-words" }, el("b", {}, c.name), el("small", {}, c.line))),
                    ...(mine.has(c.account)
                        ? [el("button", { class: "app-open", type: "button", "data-open": c.account, "aria-label": `Open ${c.name}` }, "Open")]
                        : // (With no network nothing can be added: the press is not offered.)
                          net
                          ? [el("button", { class: "app-open app-add", type: "button", "data-add": c.account, "aria-label": `Add ${c.name} to your apps` }, "Add")]
                          : []),
                ),
            ),
    );
};

const HERE_SETTINGS = () => [el("span", { class: "mark plain", "aria-hidden": "true" }, "⚙"), el("b", {}, "Settings")];
/** A sheet is up, or is no more: what is under the sheets takes no press and no key while either is. */
const under = (which: keyof typeof sheetUp) => (up: boolean) => {
    sheetUp[which] = up;
    asking = sheetUp.background || sheetUp.signed;
    for (const kid of $("stage").children) if (!SHEET_ROOTS.includes(kid.id)) kid.toggleAttribute("inert", asking);
    // (A question of Home's own comes up under the bar, where the list of alerts hangs: the list is put away.)
    if (up && panel === "alerts") closePanel();
    draw();
};
const draw = () => {
    document.body.dataset.width = widthClass(window.innerWidth);
    document.body.dataset.view = OWN.includes(view) ? "desktop" : "app";
    document.body.dataset.signed = SIGNED_IN ? "in" : "out";
    $("launcher-root").hidden = view !== "home";
    $("store-screen").hidden = view !== "store";
    $("desktop").hidden = view !== "home" && view !== "store";
    $("settings").hidden = view !== "settings";
    $("mock-app").hidden = OWN.includes(view);
    $("here").replaceChildren(...(view === "home" ? HERE_HOME() : view === "settings" ? HERE_SETTINGS() : [mark(view === "store" ? STORE_APP : view, nameOf(view === "store" ? STORE_APP : view)), el("b", {}, nameOf(view === "store" ? STORE_APP : view))]));
    if (!OWN.includes(view)) $("mock-app-body").replaceChildren(mark(view, nameOf(view)), el("h1", {}, nameOf(view)));
    // (Of the open apps' pages the one in front is shown; each is as it was left. And the panel says which are open.)
    open.seen(front());
    for (const [app, frame] of books.frames) frame.classList.toggle("on", app === view);
    document.documentElement.dataset.open = JSON.stringify({
        list: open.list(),
        front: front() ?? null,
        frames: [...document.querySelectorAll<HTMLElement>("#mock-frames .mock-frame")].map((frame) => frame.dataset.frame),
        pages: Object.fromEntries([...books.frames].map(([app, frame]) => [app, pageOf(frame)])),
        titles: Object.fromEntries(books.titles),
        heights: Object.fromEntries(books.heights),
        greeted: [...books.greeted.keys()],
        slots: [...books.slots.keys()],
    });
    // (The bell says how many notices were not seen; it stays the element it is. And the list, where it is open.)
    const bell = document.getElementById(ALERTS_BELL);
    if (bell) bellAs(bell, alertsBell(el, keeper.unseen(), panel === "alerts"));
    // (The fuel's line under the account's name: without its green while Home's host is not connected.)
    for (const bar of document.querySelectorAll<HTMLElement>("#me .fuel")) {
        bar.classList.toggle("off", !net);
        bar.title = fuelTip();
    }
    drawPanel();
    noteBadges();
    document.documentElement.dataset.chainTime = String(dummy.data.chainTime);
    for (const set of document.querySelectorAll<HTMLElement>("#mock-foot .mock-set")) set.hidden = (set.dataset.set === "badges") !== stripBadges;
    $("mock-badges").setAttribute("aria-pressed", String(stripBadges));
    $("mock-away").setAttribute("aria-pressed", String(away));
    $<HTMLButtonElement>("mock-read").disabled = !keeper.rows().length;
    $("mock-net").setAttribute("aria-pressed", String(net));
    $("mock-settings").setAttribute("aria-pressed", String(view === "settings"));
    $<HTMLButtonElement>("mock-ask").disabled = !nextAsker();
    $<HTMLButtonElement>("mock-over").disabled = !dummy.backgroundAsking.length && !dummy.signedAsking.length;
    $<HTMLButtonElement>("mock-acts").disabled = !actors().length;
    document.documentElement.dataset.acted = JSON.stringify(acted);
    document.documentElement.dataset.keeps = String(keeps);
    noteSent();
    drawStore();
    readsSeen();
    settingsUi.draw();
    sheet.draw(`${dummy.data.account} ${turn}`, background, { app: (app) => ({ name: nameOf(app) }), under: under("background") });
    readSheet.draw(`${dummy.data.account} ${turn}`, reading, { app: (app) => ({ name: named(app), label: nameOf(app) }), under: under("signed") });
    notice.draw(
        `${dummy.data.account} ${turn} ${noticesFrom}`,
        dummy.data.account,
        { backgroundActs: background.backgroundActs, signedElsewhere: reading.signedElsewhere, signedList: reading.signedList, signedMissed: reading.signedMissed, signedTold: reading.signedTold },
        {
            app: (app) => ({ name: nameOf(app) }),
            named,
            capacity: () => (dummy.data.fuel.enabled ? dummy.data.fuel.capacity : undefined),
            // (A press on the notice of a transaction this browser did not send opens the app that may read the record.)
            open: (app) => show(app),
        },
    );
    // (Nobody signed in: nobody's home screen.)
    if (!SIGNED_IN) return launcher.clear();
    launcher.draw(`${dummy.data.account} ${turn}`, {
        // (Never arranged, by a person who had starred apps before: those first. starred.ts.)
        apps: seeded(apps, { ...(kept ? { launcher: kept } : {}), ...(starred ? { favourites: starred } : {}) }),
        kept,
        counts: keeper.counts(),
        store: STORE_APP,
        offer: net,
        shown: view === "home",
        hasKeys: () => view === "home" && !asking && !panel,
        onOpen: (app) => {
            show(app);
            $(view === "store" ? "store-back" : "mock-app-back").focus({ preventScroll: true });
        },
        // (The store's word takes a moment, as it does on a network: the icon is seen to leave before it comes.)
        onRemove: (app) => new Promise((moment) => setTimeout(moment, STORE_TAKES_MS)).then(() => hooks.removeApp(app)).then((receipt) => receipt.state === "applied"),
        onKeep: (layout) => {
            kept = layout;
            keeps++;
            try {
                localStorage.setItem(KEPT, JSON.stringify(layout));
            } catch {
                // (A browser that keeps nothing: the layout lasts as long as the page.)
            }
            draw();
        },
    });
};

const home = () => {
    view = "home";
    draw();
};
document.addEventListener("click", (event) => {
    const target = event.target as Element;
    // THE NETWORK'S BUTTON AND ITS PANEL. A close takes the app's frame away and the panel stays; a row brings its app
    // to the front; a press anywhere else than in the panel closes it.
    if (target.closest("#net")) return panel === "net" ? closePanel() : openPanel("net");
    // THE BELL AND ITS LIST. A row brings its app to the front at the notice's place, and the list is put away; a
    // notice with no place inside its app opens nothing. A press anywhere else than in the list closes it.
    if (target.closest(`#${ALERTS_BELL}`)) return panel === "alerts" ? closePanel() : openPanel("alerts");
    const alert = target.closest<HTMLElement>(`#${ALERTS_PANEL} [${ALERT_APP}]`);
    if (alert) return openNotice(alert.getAttribute(ALERT_APP) ?? "", alert.getAttribute(ALERT_ID) ?? "");
    // (The strip is nobody's press in Home: an app says something, a block comes. What is open stays open.)
    const strip = target.closest("#mock-foot");
    const inPanel = target.closest("#panel-net");
    if (!inPanel && !strip && panel && !target.closest(`#${ALERTS_PANEL}`)) closePanel();
    // THE SWITCH "Notifications", in Settings and at the top of the list of alerts: the one press that has the browser
    // ask the person. Drawn again when the browser has its answer (the list stays open: its row is gone once they answered).
    if (target.closest(`[data-do="${NOTIFY_DO}"]`)) return void notifyPress(notifyDevice(), notifyKept).then(() => draw());
    const closes = inPanel ? target.closest<HTMLElement>(`[${NET_CLOSE}]`) : null;
    if (closes) {
        // (The keyboard stays in the list: on the close that took this one's place, or on what stands first.)
        const at = [...$("panel-net").querySelectorAll(`[${NET_CLOSE}]`)].indexOf(closes);
        open.close(closes.getAttribute(NET_CLOSE) ?? "");
        if (event.detail === 0) {
            const left = $("panel-net").querySelectorAll<HTMLElement>(`[${NET_CLOSE}]`);
            (left[Math.min(at, left.length - 1)] ?? $("panel-net").querySelector<HTMLElement>("button, a"))?.focus({ preventScroll: true });
        }
        return;
    }
    const row = inPanel ? target.closest<HTMLElement>("[data-open], [data-do], a") : null;
    if (row) {
        // (The mock has no website of the network's to go to: the row is drawn, and leads nowhere.)
        if (row.tagName === "A") return event.preventDefault();
        closePanel();
        if (row.dataset.open) {
            show(row.dataset.open);
            return $("mock-app-back").focus({ preventScroll: true });
        }
        if (row.dataset.do === "net-store") return show(STORE_APP);
        return home();
    }
    // (An open app's page, the mock's stand-in: "Next page" turns it, and it stays so while the app is open.)
    const next = target.closest(".mock-next")?.closest<HTMLElement>(".mock-frame");
    if (next) {
        turnTo(next, pageOf(next) + 1);
        return draw();
    }
    if (target.closest("#store-back, #mock-app-back")) return home();
    const add = target.closest<HTMLElement>("[data-add]");
    if (add?.dataset.add) {
        const app = add.dataset.add;
        // (The store answers the person's apps again by itself; the launcher puts the new one at the end of the last page.)
        void hooks.addApp(app).then(() => $("store-list").querySelector<HTMLElement>(`[data-open="${app}"]`)?.focus({ preventScroll: true }));
        return;
    }
    const opens = target.closest<HTMLElement>("#store-list [data-open]");
    if (opens?.dataset.open) {
        show(opens.dataset.open);
        return $("mock-app-back").focus({ preventScroll: true });
    }
    // (HOME'S HOST IS NOT CONNECTED from here on, or is again: the node tells the page of no block, or of each.)
    if (target.closest("#mock-net")) {
        net = !net;
        dummy.headLost(!net);
        return draw();
    }
    if (target.closest("#mock-badges")) {
        stripBadges = !stripBadges;
        return draw();
    }
    // (THE APPS AND THE CHAIN, played: each says what a plugin or a block would, and Home is told as it would be.)
    if (target.closest("#mock-notice")) return arrive();
    if (target.closest("#mock-count")) return dummy.badgeSay(COUNTED, { ...saidBy(COUNTED), count: COUNTS[countTurn++ % COUNTS.length] });
    if (target.closest("#mock-block")) return blockAt(dummy.data.chainTime + BLOCKS);
    if (target.closest("#mock-read")) return readNewest();
    if (target.closest("#mock-away")) {
        away = !away;
        return draw();
    }
    // (An app's switch of Settings: the app is followed from here on, or no longer.)
    const badged = target.closest<HTMLElement>(`#settings [data-do="${BADGE_DO}"]`);
    if (badged?.dataset.app) {
        turnBadge(badged.dataset.app);
        return draw();
    }
    // (A switch of Settings: the supervisor is asked, and the row is drawn again when its list is another.)
    const turned = target.closest<HTMLElement>(`#settings [data-do="${BACKGROUND_DO}"]`);
    if (turned?.dataset.app) return void switches.press(turned.dataset.app);
    // ("Try again", where the list could not be read: it is read again.)
    if (target.closest(`#settings [data-do="${BACKGROUND_AGAIN}"]`)) return switches.again();
    // (And a switch "Can see your activity", and its "Try again".)
    const sees = target.closest<HTMLElement>(`#settings [data-do="${SIGNED_DO}"]`);
    if (sees?.dataset.app) return void reads.press(sees.dataset.app);
    if (target.closest(`#settings [data-do="${SIGNED_AGAIN}"]`)) return reads.again();
    if (target.closest("#mock-ask")) {
        const next = nextAsker();
        if (next) ask(...next);
        return draw();
    }
    if (target.closest("#mock-over")) {
        // (The page whose question is up gives up: the call it asked in has ended. Of the two sheets, the one that is drawn.)
        const reader = document.getElementById("signed-ask") ? dummy.signedAsking[0] : undefined;
        const up = dummy.backgroundAsking[0];
        if (reader) dummy.signedOver(reader.ask);
        else if (up) dummy.backgroundOver(up.ask);
        return draw();
    }
    if (target.closest("#mock-acts")) {
        // (An app that may submits a transaction in the background: each of them in its turn.)
        const may = actors();
        if (may.length) act(may[actTurn++ % may.length]);
        return draw();
    }
    if (target.closest("#mock-settings")) {
        view = view === "settings" ? "home" : "settings";
        if (view === "settings" && !section) section = "apps";
        return draw();
    }
    if (target.closest("#mock-reset")) {
        try {
            localStorage.removeItem(KEPT);
        } catch {
            // (Nothing was kept.)
        }
        // (And nothing is kept of what was seen: nobody is followed while the sample is made anew, then the person again.)
        try {
            localStorage.removeItem(MARKS_KEY);
            localStorage.removeItem(SWITCHES_KEPT);
            localStorage.removeItem(NOTIFY_KEY);
        } catch {
            // (Nothing was kept.)
        }
        badgeSwitches = {};
        away = false;
        closePanel();
        keeper.follow(null, []);
        dummy.reset();
        seed();
        kept = read();
        keeps = 0;
        arrivals = 0;
        countTurn = 0;
        turn++;
        openAtStart();
        followNow();
        home();
    }
});
document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && panel) return closePanel();
    if (event.key === "Escape" && view !== "home" && !asking) {
        event.preventDefault();
        home();
    }
});
window.addEventListener("resize", () => {
    document.body.dataset.width = widthClass(window.innerWidth);
    // (The panel is a list or a grid by the width.)
    drawPanel();
});

/** The state the address's fragment names (the list at the top of this file); none of them: the page as it is. */
const toState = () => {
    // (The dock's own approvals, as pictures: approvals-mock.ts says the states.)
    approvalsState(location.hash, el, mark);
    const [, word, rest] = /^#(ask|settings|acts|signed-ask|signed-elsewhere|signed-missed)(.*)$/.exec(location.hash) ?? [];
    if (!word) return;
    // (The same state however the page was left: the questions that were up are over, and the sample's three apps have asked.)
    for (const one of dummy.backgroundAsking) dummy.backgroundOver(one.ask);
    for (const one of dummy.signedAsking) dummy.signedOver(one.ask);
    dummy.data.background = rest === "/apps/none" ? [] : ASKED();
    // (Who has a line about the record of what was sent: nobody, but where Settings is opened to show those switches, and
    // where a notice is to have an app to open. No app may read it: the one line there is says no.)
    const lined = (word === "settings" && (rest === "/apps" || rest.startsWith("/apps/activity"))) || word === "signed-elsewhere" || word === "signed-missed";
    dummy.data.signed = !lined ? [] : rest === "-none" ? [{ app: READER, allowed: false, at: 2 }] : READERS();
    // (What the supervisor's frame says it has: all of it, but where Settings is opened under one that has no leave to give.)
    dummy.names(rest === "/apps/activity-absent" ? ["signed-elsewhere"] : ["signed", "signed-elsewhere"]);
    // (Who is signed in: the sample's person, but in the state of an account with the longest name there is.)
    const was = dummy.data.account;
    dummy.data.account = word === "signed-elsewhere" && rest === "-long" ? LONG_PERSON : PERSON;
    // (The bar says who is signed in: drawn again where that is another account than it said. And the badges followed are that account's.)
    if (dummy.data.account !== was) {
        followNow();
        fillTop();
    }
    // (What was applied as the account while Home was closed: the supervisor's rows, the newest first, written before the
    // notice asks for them.)
    dummy.data.elsewhere = [];
    if (word === "signed-missed") for (let n = 1; n <= (rest === "-more" ? MISSED_MANY : rest === "-many" ? 3 : 1); ++n) dummy.signedFound(SENT_MISSED(n), { at: CLOSED_AT() - n * 60_000 });
    dummy.refuse("signedAnswer", word === "signed-ask" && rest === "-refused" ? "unavailable" : undefined);
    dummy.refuse("signedSet", rest === "/apps/activity-refused" ? "unavailable" : rest === "/apps/activity-soon" ? "too-soon" : undefined);
    dummy.put("signedList", rest === "/apps/activity-failed" ? { error: "unavailable" } : "answered");
    dummy.said("signedList");
    // (What the sample's supervisor refuses, and whether its list can be read, are the state's own: the browser that keeps nothing.)
    dummy.refuse("backgroundAnswer", rest === "-refused" ? "unavailable" : undefined);
    dummy.refuse("backgroundSet", rest === "/apps/refused" || rest === "/apps/activity-other" ? "unavailable" : undefined);
    dummy.put("backgroundList", rest === "/apps/failed" ? { error: "unavailable" } : "answered");
    dummy.said("backgroundList");
    // (No notice of before, nothing asked or said of what the person has seen, and nothing submitted.)
    noticesFrom++;
    missedAsked.length = 0;
    toldSeen.length = 0;
    noteSeen();
    acted.length = 0;
    actTurn = 0;
    if (word === "settings") {
        view = "settings";
        section = rest.split("/")[1] ?? "";
    } else {
        view = "home";
        const asks = word === "ask" ? rest : undefined;
        // (An app's page reads the record of what this browser sent, and the app has no line: Home's other question.)
        if (word === "signed-ask") {
            // (Whatever of Home's the person is looking at: here Settings, where the other switches are.)
            if (rest === "-settings") [view, section] = ["settings", BACKGROUND_SECTION];
            if (rest === "-after") ask(...ASKERS[0]);
            dummy.signedAsk(rest === "-long" ? LONG_READER : READER);
        }
        // (And where Home is opened to what was applied while it was closed: the page of an app that has no line yet.)
        if (word === "signed-missed" && rest === "-asked") dummy.signedAsk(ASKS_LATER);
        if (asks === "-long") ask(LONG_ASKER, LONG_REASON);
        else if (asks === "-markup") ask(ASKERS[0][0], MARKUP_REASON);
        else if (asks === "-imitates") ask(ASKERS[0][0], IMITATES_REASON);
        else if (asks !== undefined) ASKERS.slice(0, asks === "-two" ? 2 : 1).forEach((one) => ask(...one));
    }
    draw();
    // (An app acts once the list of notices listens: it does from the draw above.)
    if (word === "acts") {
        act("mail");
        if (rest === "-many") {
            act("mail", { applied: false });
            act("mail");
            act("tokens");
        }
        draw();
    }
    // (The supervisor tells of what this browser did not send once the notice listens: it does from the draw above. An
    // id told twice, and one applied as another account, are told as they came: what is made of them is Home's.)
    if (word === "signed-elsewhere") {
        dummy.signedSeen(SENT_ELSEWHERE(1));
        if (rest === "-many") {
            for (const n of [2, 2, 3]) dummy.signedSeen(SENT_ELSEWHERE(n));
            dummy.signedSeen(SENT_ELSEWHERE(4), { account: "somebody-else" });
        }
        draw();
    }
    // (And of others as they are applied, once Home is open: in the one state one of the three it listed, and one more; in
    // the other twenty more.)
    if (word === "signed-missed" && rest === "-many") for (const n of [2, 4]) dummy.signedSeen(SENT_MISSED(n));
    if (word === "signed-missed" && rest === "-more") for (let n = MISSED_MANY + 1; n <= MISSED_MANY + 20; ++n) dummy.signedSeen(SENT_MISSED(n));
};
window.addEventListener("hashchange", toState);
// (The strip's "Away": the person looks elsewhere, and an app has something to tell them just then.)
document.addEventListener("visibilitychange", () => {
    if (away && document.visibilityState === "hidden") arrive();
});

seed();
fillTop();
openAtStart();
// (What an app says changes what is drawn; and a notice of Home's own that is posted while the list of alerts is open closes the list: it hangs where the list does.)
keeper.subscribe(() => draw());
whenPosted($("bg-notice-root"), () => {
    if (panel === "alerts") closePanel();
});
hooks.myApps((now) => {
    if (!now.data) return;
    apps = now.data.map((c) => ({ app: c.account, name: c.name, about: c.line }));
    followNow();
    draw();
});
hooks.apps(
    "",
    "",
)((now) => {
    if (!now.data) return;
    listed = now.data.cards;
    draw();
});
settingsUi.mount($("settings"));
draw();
toState();
document.documentElement.dataset.ready = "1";
