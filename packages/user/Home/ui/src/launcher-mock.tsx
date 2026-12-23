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
//   #settings/general      Settings: how things look, kept as the account's settings record (settings-kept.ts) in
//                          the sample's settings file. No file yet: Auto holds, and nothing is written until a choice
//   #settings/general/retry    the file was written from somewhere else since this page read it (Dark, on another
//                          device): a choice here is not taken at first, is put into what is there now and written
//   #settings/general/outrun   the file is written from somewhere else before each write of this page: after three
//                          writes the person is told, and nothing was written
//   #settings/general/later    a later version wrote the file (Light): it is shown, every choice is off, and the
//                          reason stands beside them
//   #settings/general/refused  what the file holds is no settings record (what the dock kept before the record):
//                          nothing of it is shown, and under the reason is the one press "Start with new settings"
//                          (settings-anew.ts): Home's question, and after a yes the new settings are written
//   #settings/general/refused-changed  the same, and another device writes its settings (Dark) before this page's
//                          write: nothing is written over them, they are shown, and one line says so
//   #settings/general/refused-failed   the same, and the write is not taken (no fuel): one line says why
//   #settings/general/refused-newer    what the file holds is a later version's: the reason, and no such press
//   #fixed-later           the home screen, where a later version wrote the settings file: nothing is arranged; a
//                          long press, a second button or Space on an icon says why in one line, and its press
//                          leads to Settings, "General"; a folder's name is no field, and the line stands under it
//   #fixed-refused         the same, where what the file holds is no settings record: Settings, "General" has the
//                          press that starts with new settings, and after it the home screen is arranged as ever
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
//                          to approve, as pictures (approvals-mock.ts); and there too #host-ask-unkept, #block-offer,
//                          #block-offer-off: the bar where the settings cannot be changed
import vectors from "../../client-plugin/api/settings-vectors.txt?raw";

import type { SettingsCopy } from "../../../CommonApi/common/packages/common-lib/src/settings-open";
import { approvalsState } from "./approvals-mock";
import { namedApp } from "./arrive";
import { mountBackground } from "./background";
import { BACKGROUND_SECTION, type BackgroundSwitches, backgroundSwitches } from "./background-core";
import { BACKGROUND_AGAIN, BACKGROUND_DO, backgroundRows } from "./background-settings";
import { widthClass } from "./desk";
import "./dock.css";
import type { BackgroundHooks, BackgroundRow, SignedHooks, SignedLine } from "./hooks";
import { dummy } from "./hooks-dummy";
import * as L from "./launcher-layout";
import "./launcher-mock.css";
import { type LauncherApp, mountLauncher } from "./launcher-mount";
import { NET_CLOSE, netPanel } from "./net-panel";
import { type Books, openApps } from "./open-apps";
import { pressHold } from "./press-hold";
import { settingsView } from "./settings";
import { shownFor } from "./settings-core";
import { anewPress, askAnew } from "./settings-anew";
import { type HomeKept, cannotChange, notChanged, offWords, openHomeSettings } from "./settings-kept";
import { HomeRecord, noHomeSettings } from "./settings-record";
import { ANEW_DO, LOOK_DO, type Look, SAID_OK, anewRow, appearanceRow, lookOf, offLine, saidLine } from "./settings-rows";
import { sheetTurns } from "./sheet-turns";
import { mountNotices, mountSigned } from "./signed";
import { type SignedSwitches, signedSwitches } from "./signed-core";
import { SIGNED_AGAIN, SIGNED_DO, signedBeside, signedRows } from "./signed-settings";
import { seeded } from "./starred";
import { STORE_APP, type StoreCard } from "./store";
import { asked } from "./watch";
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
const sheetUp = { background: false, signed: false };
let asking = false;
/** The stage's children the sheets are drawn in: never inert themselves. */
const SHEET_ROOTS = ["bg-root", "signed-root"];
/** The network can be asked (the mock's own switch). */
let net = true;
/** How long the sample's store takes to answer "Remove". */
const STORE_TAKES_MS = 1000;
/** A launcher is one account's; "Reset" makes it another. */
let turn = 0;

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
// ---------------------------------------------------------------------------------------------------------
// THE ACCOUNT'S SETTINGS, as Home's page keeps them (settings-kept.ts): ONE RECORD in the sample's settings file, read
// with the id the file has and written only over what was read (hooks-dummy.ts `settingsFile`, `settingsWriteIf`).
// THE MOCK HAS NO VAULT: the file's bytes are the record's own, not sealed, and the device's copy lasts as long as
// the page. Of the record, how things look is drawn here (Settings, "General"); the home screen's layout is the
// mock's own, above. What the settings are at is noted on the page (`data-settings`).
let settingsCopy: SettingsCopy | null = null;
let settings: HomeKept | undefined;
/** What is said of a change that was not kept, until the person presses OK or a change is kept. */
let settingsSaid: string | undefined;
/** (The last word of the settings themselves about a change that was let go: said once.) */
let settingsNoticed: HomeKept["notice"];
/** Why nothing of the settings can be changed now (settings-kept.ts `cannotChange`), or undefined. */
const settingsOff = () => (settings ? cannotChange(settings.state) : undefined);
const drawSettingsSaid = () => {
    const line = $("settings-said");
    line.hidden = settingsSaid === undefined;
    line.replaceChildren(...(settingsSaid === undefined ? [] : saidLine(el, settingsSaid)));
    document.documentElement.dataset.settings = JSON.stringify({
        state: settings?.state.kind ?? null,
        look: settings ? lookOf(settings.get()) : null,
        chosen: settings?.get().appearance ?? null,
        unwritten: settings?.unwritten ?? null,
        writes: dummy.done.filter((one) => one.did === "settingsWriteIf").length,
        said: settingsSaid ?? null,
        anew: settings?.anewOffered ?? null,
        busy: anew.busy,
    });
};
/** The person starts with new settings (settings-anew.ts), as Home's page has it: its question, and one write for a yes. */
const anew = anewPress({
    settings: () => settings,
    ask: () => askAnew(el, document),
    say: (words) => {
        settingsSaid = words;
        drawSettingsSaid();
    },
    draw: () => {
        settingsUi.draw();
        drawSettingsSaid();
    },
});
/** The file was read, or a write was taken or was not: Settings is drawn again, and a change that was let go is said once. */
const settingsTold = (mine: HomeKept) => {
    if (settings !== mine) return;
    if (mine.notice && mine.notice !== settingsNoticed) {
        settingsNoticed = mine.notice;
        settingsSaid = notChanged(mine.notice);
    }
    drawSettingsSaid();
    settingsUi.draw();
    // (Whether they can be changed turned: the home screen can or cannot be arranged.)
    if (settingsOff() !== settingsOffDrawn) {
        settingsOffDrawn = settingsOff();
        draw();
    }
};
/** (What the home screen was last drawn with, of why nothing can be changed.) */
let settingsOffDrawn: string | undefined;
/** The settings are opened over the sample's file as it is now: nothing of before is kept on the device. */
const openSettings = () => {
    settingsCopy = null;
    settingsSaid = undefined;
    settingsNoticed = undefined;
    settingsOffDrawn = undefined;
    const mine = (settings = openHomeSettings({
        copy: { read: () => settingsCopy, write: (copy) => void (settingsCopy = copy) },
        seal: { seal: async (plain) => plain, open: async (sealed) => sealed },
        store: {
            read: () => asked(hooks.settingsFile),
            writeIf: async (bytes, was) => {
                const wrote = await hooks.settingsWriteIf(bytes, was);
                if (wrote.state === "refused") throw new Error(wrote.refused ?? "not written");
                return wrote.state === "written" ? { written: wrote.id } : { changed: wrote.id };
            },
        },
    }));
    mine.watch(() => settingsTold(mine));
    void mine
        .load()
        .catch(() => false)
        .then(() => settingsTold(mine));
};
/** A look is chosen: shown at once and written after a moment; where nothing can be written, or the change cannot be kept, the person is told. */
const choose = (look: Look) => {
    if (!settings) return;
    const set = settings.set({ appearance: look });
    settingsSaid = set.ok ? undefined : (settingsOff() ?? notChanged({ kind: "not-saved", refused: set.refused }));
    drawSettingsSaid();
    settingsUi.draw();
    // (The choice that holds keeps the keyboard: the rows were drawn anew.)
    document.querySelector<HTMLElement>(`#settings [data-do="${LOOK_DO}${lookOf(settings.get())}"]`)?.focus();
};
/** The bytes of the line `name` of the dock's vectors file: a record as the dock's Rust declaration writes it (Home client-plugin/api). */
const recordOfLine = (name: string) => {
    const line = vectors.split("\n").find((one) => one.startsWith(`${name} `)) ?? "";
    return Uint8Array.from(line.slice(line.lastIndexOf(" ") + 1).match(/../g) ?? [], (pair) => parseInt(pair, 16));
};
/** What the dock wrote before its settings were a record: a document as text. No settings record. */
const OLD_TEXT = () => new TextEncoder().encode(JSON.stringify({ v: 1, at: 5, values: { appearance: "light" } }));
/** A record of the version after this one: another version's, to this build. */
const NEWER = () => HomeRecord.encodeChecked({ ...noHomeSettings(), v: 2 });
/** The sample's settings file as a state of Settings, "General", has it (`how`: what follows `#settings/general/`), and the settings opened over it. */
const settingsState = (how: string) => {
    const holds = how === "later" ? recordOfLine("later") : how === "refused-newer" ? NEWER() : how.startsWith("refused") ? OLD_TEXT() : how === "retry" || how === "outrun" ? recordOfLine("appearance-dark") : undefined;
    if (holds) dummy.settingsElsewhere(holds);
    else {
        dummy.data.settingsFile = null;
        dummy.said("settingsFile");
    }
    // (Another writer before this page's write: the same bytes again, or, where this page starts anew, settings of its own.)
    if (how === "refused-changed") dummy.settingsOutrun(1, recordOfLine("appearance-dark"));
    else dummy.settingsOutrun(how === "retry" ? 1 : how === "outrun" ? 3 : 0);
    dummy.answer("settingsWriteIf", how === "refused-failed" ? { state: "refused", refused: "Not enough fuel." } : { state: "applied" });
    openSettings();
};
const settingsUi = settingsView(el, {
    shown: () => shownFor({ word: section }, document.body.dataset.width === "narrow", false),
    // (Of Home's settings only these rows are here: the other sections are empty in the mock.)
    rows: (of) =>
        of === "general"
            ? [appearanceRow(el, settings?.get(), settingsOff()), ...offLine(el, settingsOff()), ...anewRow(el, !!settings?.anewOffered, anew.busy)]
            : of === "apps"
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
    asking = sheetUp.background || sheetUp.signed;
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
    const off = settings ? offWords(settings.state) : undefined;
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
        // (Where the settings cannot be changed the layout could not be kept: nothing is arranged, and a line says why. Its press leads to Settings, "General".)
        ...(off ? { fixed: { why: off.arrange, go: off.go, onGo: () => (([view, section] = ["settings", "general"]), draw()) } } : {}),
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
    // (How things look: one of the three is chosen. And the OK of what was said of a change that was not kept.)
    const look = target.closest<HTMLElement>(`#settings [data-do^="${LOOK_DO}"]`);
    if (look?.dataset.do) return choose(look.dataset.do.slice(LOOK_DO.length) as Look);
    if (target.closest(`#settings [data-do="${ANEW_DO}"]`)) return void anew.press();
    if (target.closest(`#settings-said [data-do="${SAID_OK}"]`)) {
        settingsSaid = undefined;
        return drawSettingsSaid();
    }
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
        dummy.reset();
        seed();
        openSettings();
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
    // (The panel is a list or a grid by the width.)
    drawPanel();
});

/** The state the address's fragment names (the list at the top of this file); none of them: the page as it is. */
const toState = () => {
    // (The dock's own approvals, as pictures: approvals-mock.ts says the states.)
    approvalsState(location.hash, el, mark);
    const [, word, rest] = /^#(ask|settings|acts|signed-ask|signed-elsewhere|signed-missed|fixed)(.*)$/.exec(location.hash) ?? [];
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
    // (The bar says who is signed in: drawn again where that is another account than it said.)
    if (dummy.data.account !== was) fillTop();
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
    // (The settings file is the state's own too: none, but where Settings is opened to show what one holds.)
    settingsState(word === "settings" && rest.startsWith("/general/") ? rest.slice("/general/".length) : word === "fixed" ? rest.slice(1) : "");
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
openSettings();
draw();
toState();
document.documentElement.dataset.ready = "1";
