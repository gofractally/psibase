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
// THE ONE OFFER OF A BETTER WAY is here as Home's page has it (pwa.ts): in a tab of a browser, "Improve your
// experience" in the bar (a wide window) or as the first row of the network's panel (a narrow one), and the sheet it
// opens, drawn by the same view (improve-view.ts), with THE WARNING OF A BROWSER TAB in it. How this device reaches the
// network is the address's own state here: a tab of a browser in the states `#improve`, `#improve-sheet` and
// `#improve-asked`, and the installed app in every other (no offer, so nothing else of the mock is changed by it). Of the sheet, two things
// are the mock's stand-ins: how to install (the same heading and steps, without the drawn example and the browser's
// own question) and the desktop app's download.
//
// THE STATES A FRAGMENT OF THE ADDRESS OPENS (each is the same however the page was left before):
//   (none)                 the sample: a folder, two pages, and three apps open behind Home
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
//   #signed-ask            an app's page reads the record of what this browser sent: Home asks
//   #signed-ask-long       an app with the longest account there is, and a long name, does
//   #signed-ask-after      an app asks to act in the background, then another's page reads the record: one sheet
//                          at a time, the first that came first
//   #signed-ask-refused    the answer cannot be kept (this browser keeps nothing): the sheet says so
//   #signed-ask-lost       the page is left before the supervisor has written the answer: the first time a tab is in
//                          this state no word comes to an answer; load the page again, and the app's page asks again
//                          of a supervisor that is whole (Home gives it the answer that was pressed, and asks nobody)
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
//   #signed-keep           an app asks to keep less history on this device, fewer days and less space: Home asks, with
//                          what would go today
//   #signed-keep-days      fewer days only
//   #signed-keep-space     less space only
//   #signed-keep-nothing   fewer days, and nothing would go today
//   #signed-keep-long      an app with the longest account there is and a long name, and large figures
//   #signed-keep-again     the question as it comes again after a yes: more would go than was shown
//   #signed-keep-twice     the question whose yes makes it come again so (press "Keep less")
//   #signed-keep-refused   the yes cannot be taken (this browser keeps nothing): the sheet says so
//   #signed-keep-silent    no answer comes to the yes: the sheet says so, and what its one press is for
//   #signed-keep-after     an app's page reads the record, then another asks to keep less: one sheet at a time
//   #signed-keep-two       two apps ask to keep less, one after the other
//   #improve               Home in a tab of a browser: the offer "Improve your experience", in the bar on a wide
//                          window, the first row of the network's panel on a narrow one
//   #improve-sheet         its sheet, open: the history kept on this device may be lost in a tab, and the two ways out
//   #improve-asked         in a tab of a browser an app asks to keep less history: Home's question; while the sheet
//                          "Improve your experience" is opened over it, the question waits, and is asked again after
//   #improve-installed     Home as the installed app: no offer, and so no warning
//   #improve-node          Home in the desktop app, on a node of the person's own: none either
//   #improve-sheet-installed  the sheet as it reads once the app was installed while it was open: no warning
//   #host-ask, #role-approve, #role-layer, #role-refused (each also with -long): what the dock itself asks a person
//                          to approve, as pictures (approvals-mock.ts)
import { approvalsState } from "./approvals-mock";
import { namedApp } from "./arrive";
import { mountBackground } from "./background";
import { BACKGROUND_SECTION, type BackgroundSwitches, backgroundSwitches } from "./background-core";
import { BACKGROUND_AGAIN, BACKGROUND_DO, backgroundRows } from "./background-settings";
import { widthClass } from "./desk";
import "./dock.css";
import type { BackgroundHooks, BackgroundRow, SignedHooks, SignedKeep, SignedKeepHooks, SignedLine, SignedRemoves } from "./hooks";
import { dummy } from "./hooks-dummy";
import "./how.css";
import { IMPROVE_CLOSES, IMPROVE_OPENS, fitImprove, improveRow, improveSheet, triangle } from "./improve-view";
import * as L from "./launcher-layout";
import "./launcher-mock.css";
import { type LauncherApp, mountLauncher } from "./launcher-mount";
import { NET_CLOSE, netPanel } from "./net-panel";
import { type Books, openApps } from "./open-apps";
import { pressHold } from "./press-hold";
import { type Level, IMPROVE, exampleOf, improveAt, onComputer, wayOf } from "./pwa-core";
import { settingsView } from "./settings";
import { shownFor } from "./settings-core";
import { sheetTurns } from "./sheet-turns";
import { mountNotices, mountSigned } from "./signed";
import { type SignedSwitches, signedSwitches } from "./signed-core";
import { mountSignedKeep } from "./signed-keep";
import { SIGNED_AGAIN, SIGNED_DO, signedBeside, signedRows } from "./signed-settings";
import { seeded } from "./starred";
import { STORE_APP, type StoreCard } from "./store";
import { networkOf } from "./ways-core";
import { websiteRow } from "./website";

const hooks = dummy.hooks;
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
// (How much history this device keeps. The settings that hold, those an app asks for, and what the supervisor says
// they would take away today, in each state the address names; and a second app that asks.)
const MB = 1024 * 1024;
const NO_LIMITS: SignedKeep = { keepDays: 0, quota: 0 };
const KEEP_LESS: { was: SignedKeep; asked: SignedKeep; removes: SignedRemoves } = { was: NO_LIMITS, asked: { keepDays: 90, quota: 50 * MB }, removes: { toPruned: 12, toRemembered: 3, bytes: 4_404_019 } };
/** What the supervisor finds would go when it works the figures out again at the yes: more. */
const KEEP_MORE: SignedRemoves = { toPruned: 14, toRemembered: 5, bytes: 7_130_317 };
const KEEPS: Record<string, { was: SignedKeep; asked: SignedKeep; removes: SignedRemoves }> = {
    "-days": { was: NO_LIMITS, asked: { keepDays: 30, quota: 0 }, removes: { toPruned: 0, toRemembered: 7, bytes: 1_153_434 } },
    "-space": { was: { keepDays: 0, quota: 256 * MB }, asked: { keepDays: 0, quota: 100 * MB }, removes: { toPruned: 5, toRemembered: 0, bytes: 40_475_034 } },
    "-nothing": { was: NO_LIMITS, asked: { keepDays: 7, quota: 0 }, removes: { toPruned: 0, toRemembered: 0, bytes: 0 } },
    "-long": { was: { keepDays: 3650, quota: 1024 * MB }, asked: { keepDays: 1, quota: MB }, removes: { toPruned: 12_480, toRemembered: 1_204_377, bytes: 1_035_417_190 } },
};
const KEEPS_TOO = "mail";
const KEEP_TOO: { asked: SignedKeep; removes: SignedRemoves } = { asked: { keepDays: 30, quota: 0 }, removes: { toPruned: 0, toRemembered: 1, bytes: 164_782 } };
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
const seed = () => {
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
const sheetUp = { background: false, signed: false, keep: false };
let asking = false;
/** The stage's children the sheets are drawn in: never inert themselves. */
const SHEET_ROOTS = ["bg-root", "signed-root", "signed-keep-root"];
/** The network can be asked (the mock's own switch). */
let net = true;
/** How long the sample's store takes to answer "Remove". */
const STORE_TAKES_MS = 1000;
/** A launcher is one account's; "Reset" makes it another. */
let turn = 0;
/** The state "#signed-ask-lost" was in this tab before this load of the page (the tab's own storage; none: never). */
const LOST_KEY = "home-mock-signed-lost";
const tabKeeps = (() => {
    try {
        return window.sessionStorage;
    } catch {
        return undefined;
    }
})();
const lostBefore = !!tabKeeps && tabKeeps.getItem(LOST_KEY) !== null;

const launcher = mountLauncher($("launcher-root"));
const nameOf = (app: string) => apps.find((one) => one.app === app)?.name ?? listed.find((c) => c.account === app)?.name ?? OTHER_NAMES[app] ?? app;
const lineOf = (app: string) => apps.find((one) => one.app === app)?.about ?? listed.find((c) => c.account === app)?.line ?? "";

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
    frame.replaceChildren(el("p", { class: "mock-page" }, `Page ${page}`), el("button", { class: "press quiet mock-next", type: "button" }, "Next page"));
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
    draw();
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
let panelUp = false;
const fillPanel = () => {
    if (!panelUp) return;
    const holder = el(
        "div",
        {},
        ...netPanel(el, mark, {
            narrow: document.body.dataset.width === "narrow",
            // (In a tab of a browser, on a narrow window: the offer of a better way, the first row.)
            first: offerNow() === "row" ? [improveRow(el, triangle)] : [],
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
const drawPanel = () => {
    const section = $("panel-net");
    section.classList.toggle("open", panelUp);
    section.toggleAttribute("inert", !panelUp);
    if (panelUp) document.body.dataset.panel = "net";
    else delete document.body.dataset.panel;
    document.getElementById("net")?.setAttribute("aria-expanded", String(panelUp));
    if (panelUp) panelHold.draw();
};
const openPanel = () => {
    panelUp = true;
    drawPanel();
};
const closePanel = () => {
    if (!panelUp) return;
    const within = $("panel-net").contains(document.activeElement);
    panelUp = false;
    drawPanel();
    if (within) $("net").focus({ preventScroll: true });
};
/** An app as Home's own sentences name it: its account first (arrive.ts `namedApp`). */
const named = (app: string) => namedApp(app, nameOf(app));

// ---------------------------------------------------------------------------------------------------------
// THE ONE OFFER OF A BETTER WAY AND ITS SHEET (improve-view.ts), put in the page as Home's page puts them (pwa.ts):
// the bar's item where it touches nothing the bar holds, the panel's first row on a narrow window, and the sheet in a
// dialog of the page's own that drops from under the bar. How this device reaches the network is the state's.
// WHILE THE SHEET IS OPEN A QUESTION OF HOME'S WAITS (each sheet's `covered`): the sheet is a dialog over everything,
// and a question under it could be neither read nor answered. The question is drawn when the sheet is closed, and its
// moment of taking no answer starts then.
let levelNow: Level = "installed";
const widthNow = () => (document.body.dataset.width === "narrow" ? "narrow" : "wide");
const offerNow = () => improveAt({ level: levelNow, width: widthNow(), who: dummy.data.account });
const deviceNow = () => ({ userAgent: navigator.userAgent, maxTouchPoints: navigator.maxTouchPoints ?? 0 });
const fitUp = () => {
    const up = document.getElementById("up");
    if (up) fitImprove(el, triangle, up, $("top"), offerNow() === "bar");
};
/** A box of the mock's own where Home shows something that is not in the mock. */
const standIn = (words: string) => el("div", { class: "mock-standin" }, words);
/**
 * HOW TO INSTALL, THE MOCK'S STAND-IN. Home shows it for this browser and device (how.ts): the steps drawn as an
 * example that moves, the browser's own question on a button where it has one, and why the browser has not offered
 * (which asks the network). Here: the same heading and the same steps for this browser (pwa-core.ts `exampleOf`), and
 * a box where the drawn example is.
 */
const howStandIn = () => {
    const device = { ...deviceNow(), standalone: levelNow === "installed", canPrompt: false };
    const example = exampleOf(wayOf(device), NETWORK, device);
    if (example.kind === "done") return el("div", { class: "x" }, el("div", { class: "x-done" }, el("b", {}, "✓"), el("div", {}, el("h4", { class: "x-head" }, example.title), el("p", { class: "x-plain" }, example.text ?? ""))));
    if (example.kind !== "steps") return el("div", { class: "x" }, el("h4", { class: "x-head" }, example.title), el("p", { class: "x-plain" }, example.text ?? ""));
    return el("div", { class: "x" }, el("h4", { class: "x-head" }, `How to install: ${example.title}`), standIn("Mock: Home draws these steps here."), el("ol", { class: "x-steps" }, ...example.steps.map((step) => el("li", {}, step))));
};
let improve: HTMLDialogElement | undefined;
/** What opened the sheet: the keyboard goes back there. */
let improveFrom: HTMLElement | undefined;
const drawImprove = () => {
    if (!improve?.open) return;
    improve.querySelector(".up")?.replaceChildren(
        ...improveSheet(el, triangle, {
            level: levelNow,
            device: deviceNow(),
            network: NETWORK,
            host: networkOf(SITE.host),
            // (As on a network whose worker holds Home's shell: what only that gives is said.)
            shellKept: true,
            how: howStandIn(),
            // (On a computer Home has the desktop app's download here, from the network's Files: downloads.ts.)
            ...(onComputer({ width: widthNow(), ...deviceNow() }) ? { download: el("div", { class: "d" }, standIn("Mock: Home has the download for this computer here.")) } : {}),
        }),
    );
};
const openImprove = (from: HTMLElement | undefined) => {
    if (improve?.open) return;
    if (!improve) {
        const made = el("dialog", { id: "improve", "aria-labelledby": "improve-head" }, el("div", { class: "up-room" }, el("div", { class: "up" })));
        improve = made;
        document.body.append(made);
        // (A press beside the sheet closes it, as beside a panel of the bar's.)
        made.addEventListener("click", (event) => {
            if (event.target === made || (event.target as Element).classList.contains("up-room")) made.close();
        });
        made.addEventListener("close", () => {
            made.querySelector(".up")?.replaceChildren();
            const back = improveFrom?.isConnected && improveFrom.offsetParent !== null ? improveFrom : $("net");
            improveFrom = undefined;
            back.focus({ preventScroll: true });
            // (A question of Home's that waited while the sheet was open is asked now.)
            draw();
        });
    }
    // (Opened from the row of the network's panel: the panel goes, the sheet takes its place.)
    const inPanel = !!from?.closest(".panel");
    if (inPanel) closePanel();
    improveFrom = inPanel ? undefined : from;
    improve.showModal();
    // (A question of Home's that is up waits from now on: drawn again when the sheet is closed.)
    draw();
    improve.querySelector<HTMLElement>(".up-done")?.focus({ preventScroll: true });
};

// ---------------------------------------------------------------------------------------------------------
// ACTING IN THE BACKGROUND. What the views ask goes to the dummy, and is noted on the page for whoever reads it.
const noteSent = () => {
    document.documentElement.dataset.sent = JSON.stringify(dummy.done.filter((one) => one.did === "backgroundAnswer" || one.did === "backgroundSet").map((one) => one.with));
    // (And what was asked about the record of what this browser sent: the answers to its question, and its switches.)
    document.documentElement.dataset.reads = JSON.stringify(dummy.done.filter((one) => one.did === "signedAnswer" || one.did === "signedSet").map((one) => one.with));
    // (And the answers to its question before a limit is lowered; with the settings the supervisor holds now.)
    document.documentElement.dataset.keepSaid = JSON.stringify(dummy.done.filter((one) => one.did === "signedKeepAnswer").map((one) => one.with));
    document.documentElement.dataset.keepHolds = JSON.stringify(dummy.data.keep);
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
// HOW MUCH OF THAT RECORD THIS DEVICE KEEPS, the same way: the answer to the question before a limit is lowered.
const keeping: SignedKeepHooks = {
    signedKeepAsks: dummy.hooks.signedKeepAsks,
    signedKeepAnswer: (of, yes, shown_ms) => {
        const said = dummy.hooks.signedKeepAnswer(of, yes, shown_ms);
        noteSent();
        // (What the supervisor holds once it has answered: noted again then.)
        void said.then(noteSent);
        return said;
    },
};
// (The dock's sheets take turns: one question at a time, the first that came first.)
const sheets = sheetTurns();
const sheet = mountBackground($("bg-root"), sheets);
const readSheet = mountSigned($("signed-root"), sheets);
const keepSheet = mountSignedKeep($("signed-keep-root"), sheets);
const notice = mountNotices($("bg-notice-root"));
/** Who the sample is signed in as where no state says another. */
const PERSON = dummy.data.account;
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
    // (Of Home's settings only these rows are here: the other sections are empty in the mock.)
    rows: (of) =>
        of === "apps"
            ? [
                  // (An app's switch "Can see your activity" stands under its switch here where it has both; the apps that have only that one have rows of their own after these.)
                  ...backgroundRows(el, switches.rows(), switches.said(), (app) => ({ name: nameOf(app), mark: mark(app, nameOf(app)) }), signedBeside(el, reads.lines(), reads.said(), readRow)),
                  ...signedRows(el, reads.lines(), reads.said(), readRow, new Set(switches.rows().map((row) => row.app))),
              ]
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
const fillTop = () => {
    const who = dummy.data.account;
    const fuel = Math.round((Number(dummy.data.fuel.balance) / Number(dummy.data.fuel.capacity)) * 100);
    const line = () => {
        const bar = el("span", { class: "fuel", title: `Fuel: ${fuel}%` }, el("i"));
        (bar.firstChild as HTMLElement).style.width = `${fuel}%`;
        return bar;
    };
    $("top").replaceChildren(
        el("div", { class: "l" }, el("button", { id: "net", class: "btn", type: "button", "aria-label": `${NETWORK}: your apps`, "aria-haspopup": "true", "aria-expanded": String(panelUp), "aria-controls": "panel-net" }, el("span", { class: "mark plain", "aria-hidden": "true" }, "⌂"), el("b", {}, NETWORK), el("span", { class: "caret", "aria-hidden": "true" }, "▾"))),
        el("span", { class: "slash", "aria-hidden": "true" }, "/"),
        el("div", { id: "here" }),
        // (The one offer of a better way: put where it touches nothing, in a tab of a browser only. `fitUp`.)
        el("button", { id: "up", class: "btn", type: "button", "data-pwa": IMPROVE_OPENS, "aria-haspopup": "dialog", "aria-label": IMPROVE, title: IMPROVE, hidden: "" }),
        el("span", { class: "grow" }),
        el(
            "div",
            { class: "r" },
            el("button", { id: "me", class: "btn", type: "button", "aria-label": `Your account: ${who}, fuel ${fuel}%` }, mark(who, who, "avatar"), el("span", { class: "who" }, el("span", { class: "acct" }, `@${who}`), line()), el("span", { class: "ava" }, mark(who, who, "avatar"), line()), el("span", { class: "caret", "aria-hidden": "true" }, "▾")),
        ),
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
    asking = sheetUp.background || sheetUp.signed || sheetUp.keep;
    for (const kid of $("stage").children) if (!SHEET_ROOTS.includes(kid.id)) kid.toggleAttribute("inert", asking);
    draw();
};
const draw = () => {
    document.body.dataset.width = widthClass(window.innerWidth);
    document.body.dataset.view = OWN.includes(view) ? "desktop" : "app";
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
    drawPanel();
    // (The bar's parts are as wide as they now are: the offer's item is fitted between them again.)
    fitUp();
    drawImprove();
    $("mock-net").setAttribute("aria-pressed", String(net));
    $("mock-settings").setAttribute("aria-pressed", String(view === "settings"));
    $<HTMLButtonElement>("mock-ask").disabled = !nextAsker();
    $<HTMLButtonElement>("mock-over").disabled = !dummy.backgroundAsking.length && !dummy.signedAsking.length && !dummy.signedKeepAsking.length;
    $<HTMLButtonElement>("mock-acts").disabled = !actors().length;
    document.documentElement.dataset.acted = JSON.stringify(acted);
    document.documentElement.dataset.keeps = String(keeps);
    noteSent();
    drawStore();
    readsSeen();
    settingsUi.draw();
    // (One thing is asked at a time: while the sheet "Improve your experience" is open, a question waits.)
    const waits = <P extends object>(page: P) => ({ ...page, covered: !!improve?.open });
    sheet.draw(`${dummy.data.account} ${turn}`, background, waits({ app: (app) => ({ name: nameOf(app) }), under: under("background") }));
    readSheet.draw(`${dummy.data.account} ${turn}`, reading, waits({ app: (app) => ({ name: named(app), label: nameOf(app) }), under: under("signed") }));
    keepSheet.draw(`${dummy.data.account} ${turn}`, keeping, waits({ under: under("keep"), app: (app) => ({ name: named(app), label: nameOf(app) }) }));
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
    launcher.draw(`${dummy.data.account} ${turn}`, {
        // (Never arranged, by a person who had starred apps before: those first. starred.ts.)
        apps: seeded(apps, { ...(kept ? { launcher: kept } : {}), ...(starred ? { favourites: starred } : {}) }),
        kept,
        store: STORE_APP,
        offer: net,
        shown: view === "home",
        hasKeys: () => view === "home" && !asking && !panelUp,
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
    // (The offer of a better way, in the bar or in the panel, opens its sheet; "Done" closes it.)
    const offered = target.closest<HTMLElement>("[data-pwa]");
    if (offered?.dataset.pwa === IMPROVE_OPENS) return openImprove(offered);
    if (offered?.dataset.pwa === IMPROVE_CLOSES) return improve?.close();
    // THE NETWORK'S BUTTON AND ITS PANEL. A close takes the app's frame away and the panel stays; a row brings its app
    // to the front; a press anywhere else than in the panel closes it.
    if (target.closest("#net")) return panelUp ? closePanel() : openPanel();
    const inPanel = target.closest("#panel-net");
    if (!inPanel && panelUp) closePanel();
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
    if (target.closest("#mock-net")) {
        net = !net;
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
        // (Nobody answered the question before a limit is lowered, where that is the sheet that is drawn: it is over.)
        const keepUp = document.querySelector('#signed-ask[data-asks="keep"]') ? dummy.signedKeepAsking[0] : undefined;
        if (keepUp) {
            dummy.signedKeepOver(keepUp.ask);
            return draw();
        }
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
        dummy.reset();
        seed();
        kept = read();
        keeps = 0;
        net = true;
        turn++;
        openAtStart();
        home();
    }
});
document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && panelUp) return closePanel();
    if (event.key === "Escape" && view !== "home" && !asking) {
        event.preventDefault();
        home();
    }
});
window.addEventListener("resize", () => {
    document.body.dataset.width = widthClass(window.innerWidth);
    // (The panel is a list or a grid by the width; and the offer is in the bar or in the panel by it.)
    drawPanel();
    fitUp();
    drawImprove();
});

/** The state the address's fragment names (the list at the top of this file); none of them: the page as it is. */
const toState = () => {
    // (The dock's own approvals, as pictures: approvals-mock.ts says the states.)
    approvalsState(location.hash, el, mark);
    const [, word, rest] = /^#(ask|settings|acts|signed-ask|signed-elsewhere|signed-missed|signed-keep|improve)(.*)$/.exec(location.hash) ?? [];
    // (How this device reaches the network: a tab of a browser where the address says the offer, a node of the person's
    // own where it says that, and the installed app in every other state. The offer's sheet is closed, however the page
    // was left.)
    levelNow = word !== "improve" ? "installed" : rest.endsWith("-installed") ? "installed" : rest === "-node" ? "full" : "web";
    improve?.close();
    if (!word) {
        fitUp();
        return drawPanel();
    }
    // (The same state however the page was left: the questions that were up are over, and the sample's three apps have asked.)
    for (const one of dummy.backgroundAsking) dummy.backgroundOver(one.ask);
    for (const one of dummy.signedAsking) dummy.signedOver(one.ask);
    for (const one of dummy.signedKeepAsking) dummy.signedKeepOver(one.ask);
    dummy.data.background = rest === "/apps/none" ? [] : ASKED();
    // (Who has a line about the record of what was sent: nobody, but where Settings is opened to show those switches, and
    // where a notice is to have an app to open. No app may read it: the one line there is says no.)
    // (In a tab of a browser, an app asks to keep less history: the state of the offer in which Home's question is up.)
    const askedInTab = word === "improve" && rest === "-asked";
    const lined = (word === "settings" && (rest === "/apps" || rest.startsWith("/apps/activity"))) || word === "signed-elsewhere" || word === "signed-missed" || word === "signed-keep" || askedInTab;
    dummy.data.signed = !lined ? [] : rest === "-none" ? [{ app: READER, allowed: false, at: 2 }] : READERS();
    // (What the supervisor's frame says it has: all of it, but where Settings is opened under one that has no leave to give.)
    dummy.names(rest === "/apps/activity-absent" ? ["signed-elsewhere"] : ["signed", "signed-elsewhere"]);
    // (Who is signed in: the sample's person, but in the state of an account with the longest name there is.)
    const was = dummy.data.account;
    dummy.data.account = word === "signed-elsewhere" && rest === "-long" ? LONG_PERSON : PERSON;
    // (The bar says who is signed in: drawn again where that is another account than it said.)
    if (dummy.data.account !== was) fillTop();
    // (What was applied as the account while Home was closed: the supervisor's rows, the newest first, written before the
    // notice asks for them.)
    dummy.data.elsewhere = [];
    if (word === "signed-missed") for (let n = 1; n <= (rest === "-more" ? MISSED_MANY : rest === "-many" ? 3 : 1); ++n) dummy.signedFound(SENT_MISSED(n), { at: CLOSED_AT() - n * 60_000 });
    dummy.refuse("signedAnswer", word === "signed-ask" && rest === "-refused" ? "unavailable" : undefined);
    // (THE PAGE IS LEFT BEFORE THE SUPERVISOR HAS WRITTEN THE ANSWER: the first time a tab is in that state, no word comes
    // to an answer. Once the page was loaded again the supervisor is whole, and the app's page asks again.)
    const leaves = word === "signed-ask" && rest === "-lost";
    if (leaves) tabKeeps?.setItem(LOST_KEY, "1");
    dummy.lose("signedAnswer", leaves && !lostBefore);
    // (How much history this device keeps: the settings that hold in the state, and whether a yes can be kept.)
    const keepState = word === "signed-keep" ? (KEEPS[rest] ?? KEEP_LESS) : askedInTab ? KEEP_LESS : undefined;
    dummy.data.keep = { ...(keepState?.was ?? NO_LIMITS) };
    dummy.refuse("signedKeepAnswer", word === "signed-keep" && rest === "-refused" ? "unavailable" : word === "signed-keep" && rest === "-silent" ? "no-answer" : undefined);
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
        // (An app that may read the record asks to keep less of it: Home's question, with the supervisor's own figures. In
        // one state another app's page read the record first; in one a second app asks after it; in one the question is as
        // it comes again after a yes, and in one its yes makes it come again.)
        if (keepState) {
            if (rest === "-after") dummy.signedAsk(ASKS_LATER);
            dummy.signedKeepAsk(rest === "-long" ? LONG_READER : READER, keepState.asked, rest === "-again" ? KEEP_MORE : keepState.removes, { again: rest === "-again", ...(rest === "-twice" ? { then: KEEP_MORE } : {}) });
            if (rest === "-two") dummy.signedKeepAsk(KEEPS_TOO, KEEP_TOO.asked, KEEP_TOO.removes);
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
    // (The offer's sheet, opened as its item in the bar opens it; on a narrow window, as the panel's row does.)
    if (word === "improve" && rest.startsWith("-sheet")) openImprove(document.getElementById("up") ?? undefined);
    // (And of others as they are applied, once Home is open: in the one state one of the three it listed, and one more; in
    // the other twenty more.)
    if (word === "signed-missed" && rest === "-many") for (const n of [2, 4]) dummy.signedSeen(SENT_MISSED(n));
    if (word === "signed-missed" && rest === "-more") for (let n = MISSED_MANY + 1; n <= MISSED_MANY + 20; ++n) dummy.signedSeen(SENT_MISSED(n));
};
window.addEventListener("hashchange", toState);

seed();
fillTop();
openAtStart();
hooks.myApps((now) => {
    if (!now.data) return;
    apps = now.data.map((c) => ({ app: c.account, name: c.name, about: c.line }));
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
