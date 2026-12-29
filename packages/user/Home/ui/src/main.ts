// THE DOCK (gofractally/psibase#2444): one top-level page of
// the network's own, at `home.<network>`, that carries the account, the
// list of apps and the open apps, and runs each app's page in a frame
// under its bar, at `/@<app>/<the app's part of the address>`.
//
// ONE BAR ("the bar", below). The bar across the top is the dock's alone
// and the only bar there is: the network (a button that opens the list of
// the open apps), which app is open, and the account (a button:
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
// is an itinerary of the dock's: an app's own welcome page (one after the
// other, where there are several), and then that landing page.
import { type Appearance, type Settings, DOCK_APP, account, keepPreferences, openSettings, preferences } from "@psibase/common-lib/account";

import { askUntilAnswered, unreachedWords, nextWait } from "./reach";
// (What the dock keeps on this device is filed by network: its two stores, and where this load's chain id comes from.)
import { askNode, chainAsker, startGate } from "./by-network";
import { kept } from "./kept";
import { type AskedFrom, type Carried, accountControl, knownWho, welcomeShown, askedFrom, askedOnce, sharedAsking, stillWhereAsked, helloTo, askingWords, atListing, blockWords, carriedAdd, carriedPress, carriedWords, unpublishedWords, holdsPresses, keptPlace, mayFrame, isNetworksOwn, networksOwnKnown, asksStandingFirst, unframedGets, mayGoOn, mutedRemove, mutedWords, namedApp, mayBeAccount, strayKindOf, type StrayKind, outsideWords, refusedWords, visitorWords, sendingWords, visitorRound, forgetSent, signInAsksTab, pageAsksSignIn, pageAskGets, waitsForList, STORE_ASKS, strayWords } from "./arrive";
import { askWaits } from "./ask-waits";
import { type Goes, type Known, blockAsker, carrying as carryingFor, whatGoes } from "./what-goes";
import { type Entered, type Relay, proposedWords,  roleWordFor, sendHold, roleLeftWords, confirmDown, saysUnread, cantConfirmWords, readThrough, askTillAnswered, oneAnswer, rolesAsked, rolesDrawn, ROLES_AGAIN, ROLE_KEY, stackOnStart, stackFor, notEnteredWords, type RoleNote, roleNoteOf, roleNoteAfter, sendAfterConfirm, shownAccount, afterRemoval, appSession, barOf, billedWords, entered, inUse, levelOf, LEVEL_NAME, keysToSign, mayHandWhole, parentOf, pathWords, relayAnswer, relayBack, relayOn, relaySends, relayStart, returnedTo, stripOf, viewRefusal, roleRowWords, roleRowLabel, rowsListed, MORE_WORDS, enteredFrom, mustApprove, approvalOf, keysAfterApproval, relayAnswerAsked, type ApprovalSheet } from "./roles-core";
import { type Action, type Role, type Standing, connectRoles, connectRolesSend, makeAccountWays, makeWaysAsker, menuOffers, roles, tellRole } from "./roles-hooks";
import { accountWayRows } from "./account-ways";
import { ACCOUNT_ROW, KIND_ROOTS, type Asked, type Carrier, type KeyRow, type PageId, CARRIES, startCarrier } from "./carry";
import { PROFILE_APP, WALLET_APP, dockMayAsk, mayAskApps, throughHome } from "./asks";
// (Which app bills is the chain's word: no such service is named here.)
import { askBilling, billing, keyWords } from "./billing";
// (What the dock shows of another app's state, and what it does there: asked of the one hooks module, whichever the build has.)
import { hooks } from "#hooks";
import type { ChangedKey } from "./hooks";
// (`always`: a watch of what is known without asking. Named so here, where `known` is the start's own word.)
import { asked, known as always, mapped } from "./watch";
import { introLink } from "./intro-link";
import { isAccount, peerRouter } from "./peer";
import { schemaCheck } from "./peer-schema";
// (The one list of what each app is called: read as text, as it is written.)
import names from "../../../../../rust/psibase_client_plugin/apps.txt?raw";
import { mountLauncher } from "./launcher-mount";
import { mountBackground } from "./background";
import { BACKGROUND_SECTION, switchesWhileShown } from "./background-core";
import { BACKGROUND_AGAIN, BACKGROUND_DO, backgroundRows } from "./background-settings";
import { erasing } from "./erase-core";
import { ERASE_ASK, ERASE_NO, ERASE_YES, eraseRows } from "./erase-settings";
import { ownPage } from "./own-page";
import { accountReason, hostLink, networkWords, placeShows } from "./host-link";
import { type PressHold, pressHold } from "./press-hold";
import { settingsView } from "./settings";
import { type SectionId, deskFor, settingsAddress, settingsAt, settingsCopy, settingsStoreFor, shownFor } from "./settings-core";
import { sheetTurns } from "./sheet-turns";
import { mountNotices, mountSigned } from "./signed";
import { signedSwitchesWhileShown } from "./signed-core";
import { SIGNED_AGAIN, SIGNED_DO, signedBeside, signedRows } from "./signed-settings";

import { type Slot, WORD_BYTES, type Served, askPage, canonicalOf, goRuling, keysOpens, leftWords, mayBeFolder, servedAs, pathAsRead, posts, slotAsked, slotHello, slotKeysNotHere, slotKeysReady, slotLoaded, slotMade, slotWaited, wordOf } from "./slot";
import { forgetFragment, keptPlaceOf, placeForRound as roundPlace, takeFragment, withoutFragment } from "./kept-fragment";
import { keyNote, keyRound } from "./key-round";
import { type Opened, OPENED_BACK, OPENED_CLOSE, backOf, openedAfter, openedStill, openedWords } from "./opened";
import { type Desk, type HomeSettings, type Named, type WelcomeKnown, welcomeOnStart, ownPagePaints, waitsPlain, comesBack, HOME_SETTINGS, MEDIA_DEFAULT, mayUseMedia, frameAllow, cleanSettings, settingsKeyOf, closed, emptyDesk, isWelcomeRoute, welcomeAsked, arrivalWelcome, welcomeUnderWay, welcomeEnds, waitingWelcomeFires, nextAsked, nextKept, welcomeSteps, ICONS_KEY, MAX_ROUTE, STORE_KEY, isShown, makeFront, address, appsOf, fuelPercent, isIcon, readIcons, markPicture, whyNotShown, KEYS_APP, KEYS_NAME, appAt, appMayLeave, leaveInDock, linkWay, tabAddress, keepsOwnAddress, keysBack, keysElsewhere, keysLine, keysMayGo, keysPage, parted, partedNote, noteLines, isApp, isRoute, opened, originOf, parse, placeInDock, read, said, widthClass, mayReachClosed, REACH_DEFAULT, mayAsk, asksBlocking, asksAllowing, goneApps, MAX_APPS } from "./desk";
import { NET_CLOSE, netPanel as netPanelOf } from "./net-panel";
import { openApps } from "./open-apps";
import { stageUnderPanel } from "./panel-stage";
import { seeded, withoutStars } from "./starred";
import { submitAsked } from "./submit-asked";
import { NOT_READ, sendRead } from "./submit-read";
import { accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import "./dock.css";
import { sheetHeight } from "./ask-sheet";
import "./roles.css";
import { HOST_NO, HOST_YES, type RoleRefusal, approvalBody, barPlace, blockOffer, hostQuestion, layerBody, layerWords, notAsked, outsideQuestion, putBar, refusalSaid, refusedBy, refusedLine, refusedPlainly } from "./approvals";
import type { OpenedWindow } from "./opener";
import { loadAnewWhenKept } from "./kept-page";
import { type Outside, outsideAddress } from "./outside";
import { ENTER_ACCOUNT, enterAsked, enterHeard, listedRow, makeLoadNotes } from "./enter-ask";
import { allowStep, domainOf, hasLine, hostOf, linesKept, linesOf, ownHosts, pressedNow, questionStep, isHostDomain, underRoot, withApproval, withoutApproval } from "./hosts-core";
// (The dock as an installed app: the worker, the install, no network. All of it is in that file; it is called in `draw`, in the two panels, and once below them.)
import { brand } from "./brand";
import { pwa } from "./pwa";
// (The app store: what the dock makes of its answers. Who asks is below, "the store".)
import { type DockApp, type StoreCard, STORE_APP, calledBy, categoryLabel, namedOf, searchOf, storePage } from "./store";
// (The apps on the account's home screen: one of its own settings. What the dock makes of that list.)
import { type FileReading, CANT_APPS, added, arranged, fileSeen, frontAfter, gridList, gridOf, knownAtOnce, mayChange, removed, startCopy, watchedFile } from "./grid";
import { type May, ADD_IDS, addLands, addRowShown, cantAdd, mayAdd, mountAddField, whyNot } from "./add-field";

/**
 * What each of the network's own apps is called: the one list every client of this tree reads (psicl reads the
 * same file), so a person reads the same name everywhere. It names an app of the account's list that the store has
 * no listing of (store.ts `calledBy`).
 */
const CANDIDATES: readonly Named[] = appsOf(names);
type App = DockApp;

const here = { protocol: location.protocol, host: location.host };
/**
 * The network's PROVEN name, an account name, where it has one (asked of the supervisor once somebody is signed in).
 * What the bar shows first is the name AS PEOPLE READ IT, with the network's logo, where its profile document says
 * them (brand.ts; README, decision 42): the dock's own reading, taken while somebody is signed in and kept on the device.
 */
let networkName: string | undefined;
/** The network's host, without the port: what the header shows where the network has no name. */
const NETWORK = location.hostname.slice(location.hostname.indexOf(".") + 1);
const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

// ---------------------------------------------------------------------
// What is kept.

// EVERYTHING KEPT HERE OF AN ACCOUNT, OR OF WHAT A PERSON ARRANGED, IS FILED BY NETWORK (by-network.ts): read and
// written through `kept.local` (this device) and `kept.tab` (this tab), which say "nothing kept" and write nothing
// until this load's chain id is in. So the desks, the icons and the starting grid begin as nothing kept and are READ
// WHEN THE ID IS IN (`filedBy`, at the end of this file), before the dock starts as anybody.
let stored = read(null);
const save = () => {
    try {
        kept.local.setItem(STORE_KEY, JSON.stringify(stored));
    } catch {
        // Not kept.
    }
};

/** Who is signed in to the dock: every frame is this account's. The node's word (this host's session). */
let who: string | null = null;
/** Whether the network has answered who is signed in (arrive.ts `knownWho`): until then `who` says nothing. */
let answered = false;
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
/**
 * THE TAB IS COMING BACK BY ITSELF (desk.ts `comesBack`): nobody on this device, and the quiet round is being
 * started. Nothing is said meanwhile: the tab leaves, or, where no round is made after all, the note is drawn.
 */
let returning = false;
/**
 * THIS DEVICE CANNOT SIGN FOR THE ACCOUNT (key-round.ts; gofractally/psibase#2905): the supervisor's frame said so of
 * a call of the app in front, after it answered that call. The tab is taken to the passkey BY ITSELF ONCE for an
 * account in a tab; after that the dock's note is over the app, with the reason and the one press (`draw`). What is
 * handed in is the dock's own: who it shows, its two keepers, the app in front, this tab's storage and this tab's
 * address. Nothing of a page.
 */
const keys = keyRound({
    origin: originOf("supervisor", here),
    who: () => knownWho(answered, who),
    how: () => parted(who, device),
    front: () => active,
    // (Which accounts this tab was taken to the passkey for: by network, as an account's name is another's on another chain.)
    keeper: () => kept.tab,
    place: () => placeForRound(),
    go: (address) => location.assign(address),
    // (The app's page under the note is not drawn and takes no press or key while it is up, and has its place back
    // when it comes down: `slotIs`, the one place a frame becomes visible or pressable.)
    changed: (app) => {
        const [frame, slot] = [frames.get(app), slots.get(app)];
        if (frame && slot) slotIs(app, frame, slot);
        draw();
    },
});
// (THE PAGE IS SHOWN AGAIN AS IT WAS WHILE IT WAS LEAVING for that round: Back, in a browser that kept this page. What fails next is heard again.)
window.addEventListener("pageshow", (event) => {
    if (event.persisted) keys.shown();
});
let desk: Desk = emptyDesk();
/**
 * THE ROLES ENTERED (roles-core.ts), outermost first; empty: the person acts as themselves. The account in use is
 * the last. Everything about roles is asked of the one hooks module (roles-hooks.ts).
 */
let rolePath: Entered[] = [];
/** Said once, in the account's panel, after a role was left because the account's members changed. */
let roleSaid = "";
/**
 * Whether it is known yet if a welcome applies to this arrival (desk.ts `WelcomeKnown`): while it is not, the dock's
 * own page paints its plain ground and not the landing page (`draw`, desk.ts `ownPagePaints`).
 */
let welcomeKnown: WelcomeKnown = "decided";
/** "<A> opened <B>": the dock's notice under the bar while an app another app's page brought forward is in front (opened.ts). */
let openedBy: Opened | undefined;
/**
 * THE ACCOUNT'S OWN LIST OF APPS: one of its settings (`HomeSettings.apps`; grid.ts). Until the settings file has
 * been read since the dock started as the account, it is this device's copy of them: drawn, and no app is framed
 * from it (`listRead`; arrive.ts `waitsForList`). `listSaid`, below "the store", is told whenever what is known of
 * it changes.
 * AN ACCOUNT THAT NEVER ADDED OR REMOVED AN APP HAS THE NETWORK'S STARTING GRID, asked of the chain at each load
 * (`askStart`); until the chain has answered, what this device kept of it is drawn, and no app is framed from that
 * either (`startKept`: the network's, one copy, under a name that holds nothing of any account; filed by network,
 * and read when this load's chain id is in, `filedBy`).
 */
const startKept = startCopy(kept.local);
let startHere: string[] | undefined;
const list = gridList({
    chosen: () => settings?.get().apps,
    kept: () => startHere,
    keep: (names) => {
        startHere = [...names];
        startKept.write(names);
    },
    changed: () => listSaid(),
});
/** Whether the account's list is known: the first reading of its settings file has ended, and where the account has no list of its own the chain has answered the starting grid (until then the list is this device's copy). */
const listRead = () => list.state() === "known";
/**
 * THE DOCK'S APPS: the account's own list, each app as the dock calls it (`takeList`). NOTHING ELSE PUTS AN APP ON
 * THE HOME SCREEN. (The store's listing gives an app's name and picture where it has one, and apps.txt its name
 * where the store has none: store.ts `calledBy`.)
 */
let apps: App[] = [];
/** Whether the account's apps are known (an empty list is then "none", not "not known yet"). */
let appsRead = false;
/** Every app the store has named to the dock since it started as the account (cards of its list and its featured apps): they may be opened, in the dock or not. */
const storeKnown = new Map<string, App>();
/** The dock's apps are the list as it is now, each called as the dock knows it now. */
const takeList = () => {
    apps = gridOf(list.names(), calledBy(storeKnown, CANDIDATES));
};
/** The accounts the store was asked about by name, for an address that names an app outside the dock (`show`), or for an approval page of one (`asks`). */
const storeAskedOf = new Set<string>();
/** The requests that wait for the store's answer about an app it was asked of by name (arrive.ts `askedOnce`): the newest per app. */
const storeAsking = askedOnce<{ path: string | undefined; push: boolean; how?: Carried["how"] } & AskedFrom>();
/** The app in front; undefined: the desktop. */
let active: string | undefined;
/** Whether `app` is one of this network's apps the dock lists. The dock frames no other account's site, whatever its address names. */
const isListed = (app: string) => list.has(app) || storeKnown.has(app) || app === STORE_APP;
/** Whether `app` is in the account's dock (its own list: the apps of the home screen). */
const inDock = (app: string) => list.has(app);
/**
 * WHAT THE DOCK MAKES A FRAME FOR: an app the account HAS INSTALLED (its own list), the store, and "Account & keys"
 * (arrive.ts `mayFrame`). An app the store lists that the account has not installed is never
 * framed: its page in the store is shown instead (`show`, "carried").
 */
// (`stackAuth`: the auth services of the stack in use, once the frame has confirmed it: `roleAuth`, below.)
// (`networksOwn`: an account the store does not list that the producers speak for, as the chain answered: `standings`.
// `offered`: or one the store does list, where a row of the dock's own menu offers a page of it: roles-hooks.ts `menuOffers`.)
const mayShow = (app: string) => mayFrame({ app, inDock: inDock(app), sessionAuth: sessionAuthNow(), stackAuth: roleConfirmed && rolePath.length ? roleAuth : [], networksOwn: isNetworksOwn({ listed: isListed(app), offered: menuOffers(app), standing: standings.get(app), silent: silentOwn.has(app) }) });
/**
 * THE AUTH SERVICE OF THE ACCOUNT IN USE (the person's; the role's while in a role), as the accounts service said
 * it for THAT account: the one app the dock frames that is in nobody's list (arrive.ts `mayFrame`). It is where the
 * account's "Sign-in & security" page is. THREE STATES (roles-core.ts `oneAnswer`): not asked; could not be asked
 * (nothing is kept, and it is asked again: `askTillAnswered`); answered, which may be "it has none". Only an answer
 * for the account now in use counts: `sessionAuthNow`. The question is put once the network has said who is signed
 * in, never before; an answer for an account that is no longer the one in use is dropped.
 */
const sessionAuth = oneAnswer<string | undefined>();
const sessionAuthNow = (): string | undefined => (who ? sessionAuth.known(inUse(who, rolePath))?.answer : undefined);
/**
 * WHAT THE DOCK KNOWS NOW of the reasons a page may be framed by, WITH WHAT IT DOES NOT KNOW YET SAID AS THAT
 * (what-goes.ts `Known`; arrive.ts `framing`; gofractally/psibase#3428). `mayShow` reads the same things and says
 * "no" to what is not known: right for making a frame, and it stays the rule for that. WHAT TAKES AWAY asks this.
 * Not kept: the accounts service's answer for the account in use. Not confirmed: the stack in use (`roleAuth` is
 * then the services as LAST confirmed). Not known: where an account stands that the store has not named.
 */
const knownNow = (): Known => ({
    inDock,
    sessionAuth: who ? sessionAuth.known(inUse(who, rolePath)) : undefined,
    stack: { inUse: rolePath.length > 0, confirmed: roleConfirmed, auth: roleAuth },
    networksOwn: (app) => networksOwnKnown({ listed: isListed(app), offered: menuOffers(app), standing: standings.get(app), silent: silentOwn.has(app), account: mayBeAccount(app, accountNumber) }),
});
/** Resolves whether the auth service of the account now in use is answered (false: that account is no longer the one in use). */
const readSessionAuth = (): Promise<boolean> => {
    const as = who;
    if (!as || !answered) return Promise.resolve(false);
    const of = inUse(as, rolePath);
    const still = () => who === as && inUse(as, rolePath) === of;
    const kept = !!sessionAuth.known(of);
    const read = sessionAuth.read(of, () =>
        askTillAnswered(
            () => roles.authServiceOf(of),
            still,
            (asked) => new Promise((go) => window.setTimeout(go, nextWait(asked - 1))),
        ),
    );
    // (THE ANSWER IS KEPT NOW: what waited for it is decided, before whoever asked goes on. `settle`.)
    if (kept) return read;
    return read.then((is) => {
        if (is && still()) settle();
        return is;
    });
};
/**
 * WHERE THE PERSON WAS GOING when the dock took them to the store's page of an app they have not installed
 * (arrive.ts). The dock's own record, in this page's memory: no page is told it and none can change it. Said in the
 * dock's line over the store's page (`drawCarried`); gone when the person says "Not now", goes anywhere else, or the
 * account changes; and gone on to when the account's own list has that app (`listSaid`).
 */
let carried: (Carried & { who: string }) | undefined;
/** An address that names an account that is not one of the dock's apps: said in a line, with no frame. */
let stray: { app: string; path: string; kind: StrayKind; again?: true } | undefined;
/**
 * Where each account the store does not list stands, as the chain answered it (roles-hooks.ts `standingOf`): whether
 * there is such an account (arrive.ts `StrayKind`), and whether the producers speak for it (arrive.ts
 * `isNetworksOwn`: then its page is framed); and the requests that wait for that answer.
 * (And each app the store lists that a row of the dock's own menu offers a page of: arrive.ts `asksStandingFirst`.)
 * ASKED WHEN A PAGE OF THE ACCOUNT IS OPENED (`show`), AND WHEN ANOTHER APP'S PAGE NEEDS ITS APPROVAL PAGE (`asks`):
 * the order in which the person does the two decides nothing (gofractally/psibase#3417).
 */
const standings = new Map<string, Standing>();
/** One of the network's own pages whose frame was made and whose page never came up, while its frame is being taken away (`slotIs`). */
const silentOwn = new Set<string>();
const accountAsking = askedOnce<{ path: string; push: boolean; asker?: string; how?: Carried["how"] }>();
/**
 * THE TWO ASKINGS THEMSELVES, one in flight per app whoever wants the answer (arrive.ts `sharedAsking`): whether the
 * store lists an app, asked of it by name, and where an account stands on the chain. `show` wants them for a page
 * and `asks` for an approval page (ask-waits.ts); each does its own part with the one answer. Undefined: it could
 * not be asked.
 */
const storeFlights = sharedAsking<{ answer: StoreCard | null } | undefined>();
const standingFlights = sharedAsking<{ answer: Standing } | undefined>();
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
    loadNotes.gone(id);
    pages.delete(id);
};
/** What the registry listed for the account in use when each frame was made (enter-ask.ts, condition iv). */
const loadNotes = makeLoadNotes<PageId>();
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
 * WHAT EACH SLOT MAY SHOW (slot.ts): nothing of a frame until the word the dock made for its load has come back
 * from a document of the app's own origin, and nothing again from the moment the frame loads a document the dock
 * did not load. `left`: the apps whose page went elsewhere; the dock's cover is over their place, with the press
 * that loads the app anew.
 */
const slots = new Map<string, Slot>();
/** A window of the dock's is over the stage (`underAsking`): everything under it is inert meanwhile. */
let underAsk = false;
/** A sheet of the dock's own is over the stage, its question about background transactions or about the record of what was sent (`underSheet`): everything under it is inert meanwhile. */
let underBackground = false;
/** The stage's children the dock's own sheets are drawn in: never inert themselves. */
const SHEET_ROOTS = ["bg-root", "signed-root"];
const left = new Set<string>();
/**
 * THE OPEN APPS (open-apps.ts): those the dock holds a frame of, the one most recently in front first (`draw` says
 * which is in front). The network's panel lists them, each with its close (`netPanel`). `opens.drop` IS THE ONE WAY
 * AN APP'S FRAME IS TAKEN AWAY WITH EVERYTHING KEPT OF ITS PAGE: for a close, and for an app that left the account's
 * list (`dropGone`). A thing of this page's life: the order is kept nowhere, and nothing is written for it.
 */
const opens = openApps<HTMLIFrameElement, Slot>({
    books: { frames, titles, heights, greeted, silent, slots, left },
    forget: (frame) => forget(frame),
    front: () => active,
    onTop: (app) => {
        dropOnTop((other) => other === app);
        // ("<A> opened <B>", the dock's row under the bar: not about an app that is closed, and no "Back" to one.)
        if (openedBy && (openedBy.asker === app || openedBy.app === app)) openedBy = undefined;
    },
    // (Where it was is not kept either: it opens at its first page the next time.)
    unkept: (app) => {
        closed(desk, app);
        save();
    },
    home: () => goHome(),
    draw: () => draw(),
});
/** A word for one load: random, from the browser. */
const freshWord = () => wordOf(crypto.getRandomValues(new Uint8Array(WORD_BYTES)));
/** The rule's word for a frame, put on the frame and the stage. THE ONE PLACE a frame becomes visible or pressable. */
const slotIs = (app: string, frame: HTMLIFrameElement, slot: Slot) => {
    if (frames.get(app) !== frame) return;
    slots.set(app, slot);
    // (AND A FRAME THAT ASKED FOR SOMEBODY, `signInAsked`: the dock's words are over its place from then on, whether
    // its page had come up or not. An app's own page that said hello and then asked is as covered as a slot is.)
    // (AND THE APP THE DOCK'S NOTE IS OVER because this device cannot sign for the account, key-round.ts: its page is
    // as covered, until the note comes down.)
    const covered = !!slot.cover || atSignIn.has(frame) || keys.note()?.app === app;
    // (Not drawn, dock.css; and `inert`: no press, no key, and the focus leaves a document that had it.)
    if (covered) frame.dataset.waiting = "1";
    else delete frame.dataset.waiting;
    frame.toggleAttribute("inert", covered || underAsk || underBackground);
    // (The keys were in the document that is now covered: they come back to the dock.)
    if (covered && document.activeElement === frame) frame.blur();
    const was = `${silent.has(app)}${left.has(app)}`;
    if (slot.cover === "silent") silent.add(app);
    else silent.delete(app);
    if (slot.cover === "left") left.add(app);
    else left.delete(app);
    // ONE OF THE NETWORK'S OWN PAGES THAT DID NOT COME UP (framed only because the producers speak for its account:
    // arrive.ts `isNetworksOwn`; its site does not let the dock frame it): it is not a page of the dock's. Its frame
    // is taken away and the address gets the dock's plain line (`dropGone`, through `show`). Not kept: the next
    // time it is asked for it is tried again.
    // (The same for an app the store lists that was framed so because the dock's menu offers a page of it,
    // `menuOffers`: its frame is taken away, and through `show` it has its page in the store, as a listed app has.)
    if (slot.cover === "silent" && !inDock(app) && isNetworksOwn({ listed: isListed(app), offered: menuOffers(app), standing: standings.get(app) }) && !mayFrame({ app, inDock: false, sessionAuth: sessionAuthNow(), stackAuth: roleConfirmed && rolePath.length ? roleAuth : [] })) {
        silentOwn.add(app);
        dropGone();
        silentOwn.delete(app);
        // (Taken away. Or kept, by the one rule: a service of the stack as last confirmed, while the stack is confirmed
        // again, what-goes.ts. The dock's words for a page that did not come up are then over its place, below.)
        if (frames.get(app) !== frame) return;
    }
    // ("Account & keys": the dock's own line over its place goes when it is shown, and says so when it did not come up.)
    if (app === KEYS_APP) drawKeysLine();
    if (app === active && was !== `${silent.has(app)}${left.has(app)}`) draw();
};
/**
 * How long a frame's document may be loaded without a word before the dock says the app cannot open here. A host
 * that refuses the dock (a browser that does not say which page asks: desk.ts `whyNotShown`), an app whose policy
 * does not let the dock frame it, or a node from before 2026-12-10 that sends a frame without a session at the
 * app's host to the sign-in page: the frame is then an empty box that says nothing, and this is how the dock knows.
 */
const HELLO_WAIT_MS = 2500;

/**
 * A TAB OF ITS OWN, AT THE ADDRESS THE DOCK MAKES OF `href` (desk.ts `tabAddress`): an ordinary web address or a host
 * of the network that keeps its own address, as it is; A PLACE OF AN APP, AT THE DOCK'S OWN ADDRESS FOR IT. No tab is
 * ever opened at an app's own address. The new page gets no hold on this one. THE ONE PLACE THE DOCK'S PAGE OPENS A TAB.
 */
const ownTab = (href: string) => {
    const to = tabAddress(href, here);
    if (to) window.open(to, "_blank", "noopener,noreferrer");
};

/**
 * THE APP IN FRONT ASKS FOR ANOTHER APP (a plain link to it, `dock.open`): it is shown IN THE DOCK if the account
 * has it installed. One the store lists that the account has NOT installed is never opened for a page's asking (a
 * page can ask with nobody pressing anything): the dock shows that app's page in the store and keeps the place
 * (`show`). An app the dock has not heard of yet is asked of the store, once;
 * what the store does not list is shown only if it is one of the network's own pages (arrive.ts `isNetworksOwn`), and
 * gets the dock's plain line if not (`show`): NO TAB IS OPENED AT AN APP'S OWN ADDRESS. Only a host that keeps its own
 * address (desk.ts `keepsOwnAddress`: the network's front page, say) gets a tab of its own, while the press that asked
 * is fresh.
 */
const openFor = (asker: string, app: string, path: string | undefined) => {
    // (Listed; or not asked of the store yet, or being asked now: `show` asks it once and keeps the newest request
    // while the answer is on its way. A SECOND REQUEST MEANWHILE IS NOT "the store does not list it": no tab.)
    if (isListed(app) || mayShow(app) || !keepsOwnAddress(app) || (carry && (!storeAskedOf.has(app) || storeAsking.waits(app)))) return show(app, path, true, asker);
    ownTab(`${originOf(app, here)}${path ?? "/"}`);
};

const appOf = (name: string): Named | undefined =>
    apps.find((a) => a.app === name) ?? storeKnown.get(name) ?? CANDIDATES.find((a) => a.app === name) ?? (name === STORE_APP ? { app: STORE_APP, name: "App Store", about: "" } : undefined) ?? (name === KEYS_APP ? { app: KEYS_APP, name: KEYS_NAME, about: "" } : undefined);

// ---------------------------------------------------------------------
// Frames.

/**
 * How long the dock waits for the node's word on a path before it starts the path as it is (as the dock's page
 * starts, its requests wait behind one another). The word is still taken when it comes: if the path is served with
 * the slash after all, the dock loads it anew at that path (`loadAnew`).
 */
const CANONICAL_WAIT_MS = 400;
/** And how long the node is given to answer at all. */
const CANONICAL_ASK_MS = 10_000;
/** What the node said of a path of an app, kept for this page's life: `<app> <path>` to the path the dock starts. */
const canonical = new Map<string, string>();
/** THE PATH THE NODE SERVES (slot.ts `canonicalOf`): asked through the dock's own host, as it is and with the slash, at once. */
const canonicalPath = async (app: string, path: string): Promise<string> => {
    const pathname = path.slice(0, path.search(/[?#]/) < 0 ? path.length : path.search(/[?#]/));
    const one = async (at: string): Promise<Served> => {
        try {
            // (FOR THE ACCOUNT THAT IS SIGNED IN: asks.ts has no address for a visitor, whose path is started as written.)
            const address = throughHome(who, app, at);
            if (!address) return "none";
            const reply = await fetch(address, { cache: "no-store", signal: AbortSignal.timeout(CANONICAL_ASK_MS) });
            const said = reply.status === 502 ? ((await reply.json().catch(() => undefined)) as { error?: unknown } | undefined) : undefined;
            return servedAs(reply.status, said?.error);
        } catch {
            return "none";
        }
    };
    const [asIs, slashed] = await Promise.all([one(pathname), one(`${pathname}/`)]);
    return canonicalOf(path, asIs, slashed);
};

const frameFor = (app: string, path: string): HTMLIFrameElement => {
    const had = frames.get(app);
    if (had) return had;
    const frame = document.createElement("iframe");
    // The app keeps its own origin (and with it its own session and storage); it cannot navigate this tab or open
    // windows. Downloads are the file store's.
    frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-forms allow-downloads");
    // (The camera and microphone only for an app the account lets have them: desk.ts `frameAllow`. Read as the frame
    // is made: a change of the setting holds from the next time the app's frame is made.)
    frame.setAttribute("allow", frameAllow(settingsNow(), app));
    frame.dataset.app = app;
    // NOT SHOWN UNTIL ITS PAGE HAS SAID HELLO WITH THE WORD OF ITS LOAD (dock.css; slot.ts): a page takes the
    // person's scheme as its library starts, and until then its box could be the other scheme's inside this
    // shell; and a document that does not bring the word back is one the dock knows nothing of, under this app's name.
    // The stage behind it is the dock's own ground. (A page that never says hello is never shown: the dock's note
    // is what is there when the wait runs out.)
    frame.dataset.waiting = "1";
    frame.toggleAttribute("inert", true);
    frame.title = appOf(app)?.name ?? app;
    if (who) loadNotes.made(nextPage, inUse(who, rolePath), listedNow());
    pages.set(nextPage++, { app, frame });
    // THE DOCK STARTS THIS LOAD (slot.ts): a fresh word for it, and the path it starts, as the document there will
    // read its own. ("ACCOUNT & KEYS": a second word, for the dock's `keys-open`, to the slot the dock opened as
    // that, posted when its hello is taken.)
    //
    // AT THE PATH THE NODE SERVES: a folder of the app's site asked without its slash is answered with a redirect
    // to the path with it, and the page there would say a path the dock did not start. So for a path that may be
    // a folder the node is asked first (once for each path, while this page lives), and the load is started when
    // it has answered: at the path with the slash if that is how it is served, and the app's place and the tab's
    // address then say that path too.
    const own = originOf(app, here);
    const key = `${app} ${path}`;
    // (FOR A VISITOR THE NODE IS NOT ASKED: it answers nobody through the dock's host. The path is started as written.)
    const known = !who ? path : (canonical.get(key) ?? (app === KEYS_APP || !mayBeFolder(path) ? path : undefined));
    const made = slotMade(freshWord(), pathAsRead(own, known ?? path), app === KEYS_APP ? freshWord() : undefined);
    /** The dock has given the frame its address: a `load` before that is the empty frame's own and counts for nothing. */
    let started = false;
    const start = (at: string) => {
        started = true;
        frame.src = `${own}${at}`;
    };
    if (known !== undefined) start(known);
    else {
        const asked = canonicalPath(app, path);
        /** The node had not answered in time and the path was started as written. */
        let late = false;
        void Promise.race([asked, new Promise<undefined>((done) => window.setTimeout(() => done(undefined), CANONICAL_WAIT_MS))]).then((at) => {
            if (frames.get(app) !== frame) return;
            if (at === undefined) {
                late = true;
                return start(path);
            }
            if (at !== path) {
                const slot = slots.get(app);
                if (slot) slots.set(app, { ...slot, path: pathAsRead(own, at) });
                if (desk.routes[app] === path) {
                    desk.routes[app] = at;
                    save();
                    if (app === active) history.replaceState(null, "", placeOf(app, at));
                }
            }
            start(at);
        });
        void asked.then((at) => {
            canonical.set(key, at);
            // (The answer came after the path was started as written, and it is served with the slash: the frame is
            // on its way to a page the dock did not start. The dock starts that page itself.)
            if (late && at !== path && frames.get(app) === frame) loadAnew(app, frame, at);
        });
    }
    frame.addEventListener("load", () => {
        if (!started) return;
        // EVERY LOAD. At the frame's FIRST the word is posted to the frame's window FOR THE APP'S ORIGIN ONLY: a
        // document of another origin is never handed it. At any later one (the page moved itself, or was loaded
        // again) nothing is posted: the word is dead and the slot covered at once.
        if (frames.get(app) !== frame) return;
        const slot = slotLoaded(slots.get(app) ?? made);
        slotIs(app, frame, slot);
        const word = posts(slot);
        if (word === undefined) return;
        frame.contentWindow?.postMessage({ dock: 1, type: "word", word }, own);
        // (The wait before the dock says anything is counted from the load.)
        setTimeout(() => {
            const now = slots.get(app);
            if (now) slotIs(app, frame, slotWaited(now));
        }, HELLO_WAIT_MS);
    });
    $("stage").append(frame);
    frames.set(app, frame);
    slots.set(app, made);
    return frame;
};

/**
 * THE DOCK LOADS ANOTHER PAGE IN AN APP'S SLOT: the frame there is taken away with its document (what it had open
 * through the dock goes with it, as at any load) and a new one made at `to`, with a word of its own. The app's
 * place, and the tab's own address while the app is in front, are that path.
 */
const loadAnew = (app: string, frame: HTMLIFrameElement, to: string) => {
    forget(frame);
    frame.remove();
    frames.delete(app);
    slots.delete(app);
    greeted.delete(app);
    frameFor(app, to);
    desk.routes[app] = to;
    // (What the page before said of itself is not the new page's; it says its own.)
    titles.delete(app);
    save();
    if (app === active) {
        const url = placeOf(app, to);
        if (url !== `${location.pathname}${location.search}${location.hash}`) history.replaceState(null, "", url);
        draw();
    }
};

const pageOfWindow = (source: MessageEventSource | null): (Shown & { id: PageId }) | undefined => {
    for (const [id, shown] of pages) if (shown.frame.contentWindow === source) return { id, ...shown };
    return undefined;
};

const tell = (app: string, message: object) => frames.get(app)?.contentWindow?.postMessage({ dock: 1, ...message }, originOf(app, here));

/** The one supervisor for every app here, and what it carries (carry.ts). Made when somebody is signed in. */
let carry: Carrier | undefined;
// (The hooks of roles ask the registry's own client plugin, as its view, through the one supervisor: the dock's hooks.)
connectRoles((of) => hooks.rolesOf(of), () => knownWho(answered, who));
connectRolesSend((action, payload) => (carry && who ? carry.roles(action, who, payload) : Promise.reject(new Error("no supervisor yet"))));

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
const peer = peerRouter({
    who: () => (peerReady() ? who : null),
    tell: (id, message) => {
        const shown = pages.get(id);
        shown?.frame.contentWindow?.postMessage(message, originOf(shown.app, here));
    },
    serves: (app) => apart === undefined && isListed(app),
    // (Only an app in the account's own dock: one it removed, or never added, reaches nobody while closed.)
    reachClosed: () => (peerReady() ? apps.map((a) => a.app).filter((app) => mayReachClosed(settingsNow(), app)) : []),
    // WHO IS A CONTACT OF THE ACCOUNT, THE DOCK DOES NOT KNOW: such a list is private and on a device, kept by an app,
    // and the dock names no app as its keeper. So nobody is one: "are you there?" is answered to nobody, and what
    // another account sends unasked is a request (peer.ts `REQUESTS_PER_SENDER`, `REQUESTS_ALL`). The router asks
    // what it is handed here: a real answer is handed once the account's own settings name which of its apps says it.
    isContact: () => always(false),
    // WHERE AN ACCOUNT IS ASKED FOR: the node its public profile names (Profiles `provider`), as the profiles plugin
    // answers it live to the dock (the dock's hooks). None named, or this node: here.
    providerOf: (other) => (isAccount(other) && mayAskApps(who) ? mapped(hooks.provider(other), (named) => (named && named !== ownProvider() ? named : null)) : always(null)),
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
            codec: () => import("./intro-codec").then((m) => m.resolvedIntroCodec(async (query) => {
                const address = throughHome(who, "accounts", "/graphql");
                if (!address || who !== as) throw new Error("the account has changed");
                const reply = await fetch(address, { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query, signal: AbortSignal.timeout(10_000) });
                if (!reply.ok) throw new Error("account names unavailable");
                return (await reply.json()).data?.accountNames;
            })),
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
    wake: (app) => {
        if (!peerReady() || !inDock(app) || frames.has(app)) return;
        const route = desk.routes[app];
        frameFor(app, route && !isWelcomeRoute(route) ? route : "/");
        draw();
    },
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
    slots.clear();
    left.clear();
    opens.clear();
};

// ---------------------------------------------------------------------
// Showing.

/**
 * A VISITOR, AND THE APP IN FRONT ANSWERS ONLY SOMEBODY (the node sent its frame to the network's sign-in page): THE
 * DOCK TAKES THE TAB TO THE SIGN-IN PAGE ITSELF, and they come back here signed in. The owner, 2026-12-19: "This
 * should just take me to the signin page, not an error and after signin then redirect".
 *
 * WHAT SAYS SO IS THE SIGN-IN PAGE, NOT SILENCE (arrive.ts `signInAsksTab`): framed by the dock, that page shows
 * nothing and asks the dock for the tab. Heard FROM THE SLOT'S OWN FRAME WINDOW, at that page's own origin, both as
 * the browser reports them (`signInAsked`, from the one place a frame's message is taken): the frame is then known
 * to hold the sign-in page (`atSignIn`), for as long as it is the slot's frame. A page that says no hello and
 * nothing else starts no round: the dock's line, as before.
 *
 * OR THE APP'S OWN PAGE SAYS SO, one that did come up (its host answers nobody too) and is for somebody only: the
 * library's asking for sign-in (arrive.ts `pageAsksSignIn`), pressed for or not, heard from the slot's own frame
 * window at the app's own origin. It is taken by the same function (`signInAsked`), so the frame is marked the same
 * way (`atSignIn`: its place needs somebody, whichever of the two pages said it), its page is not drawn and takes no
 * press from then on (`slotIs`), and all that follows holds for it.
 *
 * THE ROUND IS THE BAR'S OWN, started as the bar's call starts it (`account.signIn` with `placeForRound()`): the same
 * address of the sign-in page, the same request, and the place to come back to is THIS TAB'S ADDRESS, the dock's own,
 * without its fragment. Nothing a link, a page or the message said is in it but the path the dock is already at. No
 * app is named.
 *
 * ONCE FOR A PLACE (arrive.ts `visitorRound`): back at the same place still nobody, the dock's line is shown and
 * nobody is taken again. Only for a visitor KNOWN to be one, and only for the app in front: an app whose frame was
 * sent to sign in behind another, or behind the welcome, takes nobody anywhere until it is in front (`showVisitor`).
 * `sending`: the app the round was started for, while the tab is on its way (the dock says so over its place).
 */
const atSignIn = new WeakSet<HTMLIFrameElement>();
let sending: string | undefined;
const sendVisitor = (app: string): void => {
    const frame = frames.get(app);
    if (sending !== undefined || app !== active || !frame || !atSignIn.has(frame) || knownWho(answered, who) !== null) return;
    if (visitorRound(tabKeeper(), withoutFragment(hereNow()).place, Date.now()) !== "round") return;
    sending = app;
    draw();
    // (The round did not leave: the dock's line, with the bar's call. What was kept stays: they were not taken.)
    void account.signIn({ path: placeForRound() }).catch(() => {
        sending = undefined;
        forgetSent(tabKeeper());
        draw();
    });
};
/**
 * The sign-in page asked for the tab from `frame`, the frame of `app`'s slot (held by the caller: the window and the
 * origin). Ruled on ONCE for a frame: a second asking from the same document is not a second coming to the place.
 * (A page the dock did not load has no say, here as everywhere: slot.ts `left`.)
 */
const signInAsked = (app: string, frame: HTMLIFrameElement): void => {
    if (frames.get(app) !== frame || left.has(app) || atSignIn.has(frame)) return;
    atSignIn.add(frame);
    // (Its place is the dock's from here on: a page that had come up is not drawn and takes no press. `slotIs`.)
    const slot = slots.get(app);
    if (slot) slotIs(app, frame, slot);
    sendVisitor(app);
    // (Not taken, `visitorRound` said "line": the dock's line is over the place at once, not when the wait runs out.)
    if (app === active) draw();
};
// (THE PAGE IS SHOWN AGAIN AS IT WAS WHILE IT WAS LEAVING: Back from the sign-in page, in a browser that kept this
// page. They are back as nobody: the dock's line, and the record is let go as it is where the page is loaded anew.)
window.addEventListener("pageshow", (event) => {
    if (!event.persisted || sending === undefined) return;
    sending = undefined;
    forgetSent(tabKeeper());
    draw();
});
// (AND IT IS LOADED ANEW, whatever it was doing: a kept document's supervisor frame is on no host. ./kept-page.ts)
loadAnewWhenKept(window, () => location.reload());

/**
 * "ACCOUNT & KEYS" WHOSE KEYS ARE NOT IN THE DOCK'S FRAME (gofractally/psibase#3338; desk.ts `keysElsewhere`): a
 * browser that keeps a framed origin's storage apart shows the sign-in page, framed here, no session of its own, and
 * that page then says so (`keys-not-here`) and draws nothing. THE TAB GOES TO THAT PAGE'S OWN KEYS, by the dock's own
 * round (`account.manage`, as "Account & keys" starts it where this device's supervisor is not the dock's account).
 *
 * `keysFrom`: the dock's address from which the view was last opened by a press (the place before it); none where
 * the address itself named the view. `keysGoing`: the tab is on its way; the dock's line says so (`drawKeysLine`).
 *
 * BEFORE THE TAB LEAVES, NOTHING OF THE VIEW IS LEFT IN THIS PAGE: its frame is taken away, the tab's entry for it
 * becomes the place before (`back`), and the stage is what that address says. So the way back the sign-in page is
 * given is that place, Back from the sign-in page is that place, and a browser that kept this page and shows it again
 * shows that place: never the view, whose frame would say the same and send the tab away again.
 */
let keysFrom: string | undefined;
let keysGoing = false;
const dropKeys = () => {
    // (As a close does, open-apps.ts: what is on top of the stage for it goes first, and the desk keeps no place of it.)
    dropOnTop((app) => app === KEYS_APP);
    opens.drop(KEYS_APP);
    closed(desk, KEYS_APP);
    save();
};
const keysToTab = (back: string): void => {
    if (keysGoing) return;
    dropKeys();
    keysFrom = undefined;
    keysGoing = true;
    history.replaceState(null, "", back);
    byAddress();
    // (The round did not leave: the line goes, and the person is where they were.)
    void account.manage({ path: placeForRound() }).catch(() => {
        keysGoing = false;
        draw();
    });
};
// (THE PAGE IS SHOWN AGAIN AS IT WAS WHILE IT WAS LEAVING: Back from the sign-in page, in a browser that kept this
// page. It is at the place before already; the line goes.)
window.addEventListener("pageshow", (event) => {
    if (!event.persisted || !keysGoing) return;
    keysGoing = false;
    draw();
});

/**
 * NOBODY IS SIGNED IN, and an address (or the welcome's own press, or the page in front) names an app: ITS PAGE IS
 * FRAMED IN A SLOT AS ANY APP'S IS, under the same rule (slot.ts: not drawn, and told nothing, until it says hello
 * with the word of its load), AND IT IS TOLD THAT NOBODY IS SIGNED IN. Which apps a visitor sees is not the dock's
 * to say and no app is named here: an app whose own host answers nobody (it made itself public, `http.setPublic`)
 * comes up; any other is sent to the sign-in page by the node, which asks the dock for the tab: its place stays
 * covered and the dock takes the tab to sign in itself, once for a place (`sendVisitor`; back as nobody, the dock's
 * line, `draw`). Nothing is kept (there is no account to keep it for), nothing is carried to a
 * supervisor, and the node is not asked about the app through the dock's own host (it answers nobody there).
 * (Not "Account & keys": that is an account's.)
 */
const showVisitor = (app: string, path: string | undefined, push: boolean, asker?: string): void => {
    if (app === KEYS_APP) return;
    const loaded = frames.has(app);
    const route = path ?? desk.routes[app] ?? "/";
    openedBy = openedAfter(openedBy, active, app, asker ? { app: asker, at: desk.routes[asker] ?? "/" } : undefined);
    active = app;
    desk.routes[app] = route;
    const url = address(app, route);
    if (push && url !== hereNow()) history.pushState(null, "", url);
    frameFor(app, route);
    // Loaded already and asked for another place: the app is told, and goes there itself.
    if (loaded && path !== undefined) tell(app, { type: "route", path });
    draw();
    keyboardTo(app);
    // (Its frame was sent to sign in while it was not in front: now that it is, as when that page asks in front.)
    sendVisitor(app);
};

/**
 * Shows `app` at `path` (its last route if none is given). `push`: a new entry in the tab's history. `asker`: the app
 * whose page asked for it, if one did.
 *
 * EVERY WAY AN APP COMES TO THE FRONT GOES THROUGH HERE (the tab's address, Back and Forward, a row of the dock's
 * own, another app's page), and so does the one rule: ONLY AN APP THE ACCOUNT HAS INSTALLED IS FRAMED.
 */
const show = (app: string, path: string | undefined, push: boolean, asker?: string, how?: Carried["how"]): void => {
    if (!isApp(app)) return;
    if (!who) return showVisitor(app, path, push, asker);
    // (A role was left unasked and the notice is not acknowledged: NO APP IS FRAMED meanwhile. It comes up on OK.)
    if (roleLeft) return void (roleLeft = { ...roleLeft, front: app, at: path, listed: false });
    // (Whether it is the auth service of an account on the stack in use is not known until the frame has confirmed
    // the stack: shown through here again when it has.)
    if (!mayShow(app) && rolePath.length && !roleConfirmed) {
        const as = who;
        const before = rolePath;
        return void roleWaiters.push(() => void (who === as && (roleLeft || rolePath === before) && show(app, path, push, asker, how)));
    }
    // (Whether it is the account in use's own auth service is not known yet: asked of the accounts service first.)
    // (AN ARRIVAL WAITS FOR THE ANSWER: "could not be asked" is not "it is not this account's", and concludes nothing.)
    if (!mayShow(app) && !sessionAuth.known(inUse(who, rolePath))) {
        const as = who;
        const of = inUse(who, rolePath);
        // (The role was left unasked meanwhile: the app asked for is the one that comes up on OK, `roleLeft`.)
        return void readSessionAuth().then((is) => who === as && (roleLeft ? show(app, path, push, asker, how) : is && inUse(as, rolePath) === of && show(app, path, push, asker, how)));
    }
    // Which apps are the account's is not known yet: shown when it is.
    // (Or the list is only this device's copy of the account's settings: NO APP IS FRAMED FROM THE COPY. What was
    // asked for waits until the settings file has been read and is shown through here again, by the list as it is
    // then: `known`.)
    if (!appsRead || waitsForList(app, listRead())) {
        pending = { app, path, push, ...(asker ? { asker } : {}), ...(how ? { how } : {}) };
        // (Where the chain could not be asked which apps the network starts an account with, it is asked again for
        // this request: `askStart` asks nothing where that is not wanted, or is on its way.)
        askStart();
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
    // ONLY AN APP THE ACCOUNT HAS INSTALLED IS SHOWN (arrive.ts `mayFrame`). No frame is made for any other, nothing
    // of it is loaded, it is told nothing and entered as nobody.
    if (!mayShow(app)) {
        // (A NAME NO ACCOUNT CAN HAVE: nothing is asked about it, of the store or anybody. arrive.ts `mayBeAccount`.)
        if (!mayBeAccount(app, accountNumber)) {
            carried = undefined;
            stray = { app, path: route, kind: "none" };
            active = undefined;
            drawDesktop();
            return draw();
        }
        // WHETHER THE STORE LISTS IT is asked of the store's own plugin, about that one account, once.
        // (A SECOND REQUEST WHILE THE ANSWER IS ON ITS WAY takes the first one's place and waits with it: it is not
        // taken for "the store does not list it". arrive.ts `askedOnce`.)
        if (!storeKnown.has(app) && carry && storeAsking.waits(app)) return void storeAsking.want(app, { path, push, ...askedFrom({ asker, how }, active), ...(how ? { how } : {}) });
        if (!storeKnown.has(app) && carry && !storeAskedOf.has(app)) {
            storeAskedOf.add(app);
            storeAsking.want(app, { path, push, ...askedFrom({ asker, how }, active), ...(how ? { how } : {}) });
            const as = who;
            const again = () => {
                if (who !== as) return;
                const wanted = storeAsking.take(app);
                // (Only if the person is still where they asked from: arrive.ts `stillWhereAsked`.)
                if (wanted && stillWhereAsked(wanted, active)) show(app, wanted.path, wanted.push, wanted.asker, wanted.how);
            };
            // THE STORE'S ANSWER, which may be "not listed". WHERE IT COULD NOT BE ASKED (the store's plugin could not
            // start, or its answer failed) that is NOT "the store does not list it": NOTHING IS KEPT of the asking
            // (the next request asks anew), the dock's line says that the store cannot be reached, and its one
            // press asks again. Nothing asks again by itself.
            // (ONE ASKING, whoever else wants the answer meanwhile: `storeFlights`.)
            return void storeFlights
                .ask(app, () => asked(hooks.app(app)).then((answer) => ({ answer }), () => undefined))
                .then((said) => {
                    if (who !== as) return;
                    if (said) {
                        if (said.answer) noteCards([said.answer]);
                        return again();
                    }
                    storeAskedOf.delete(app);
                    const wanted = storeAsking.take(app);
                    if (!wanted || !stillWhereAsked(wanted, active)) return;
                    carried = undefined;
                    stray = { app, path: wanted.path ?? "/", kind: "unasked" };
                    active = undefined;
                    drawDesktop();
                    draw();
                });
        }
        // LISTED, AND NOT INSTALLED: the app's own page IN THE STORE, where the person may add it; the dock keeps
        // where they were going, says it over that page, and goes on if the app is added (`listSaid`).
        // (NOT YET FOR AN APP A ROW OF THE DOCK'S OWN MENU OFFERS A PAGE OF, while the chain has not said where its
        // account stands: that is asked first, below, and what was asked for comes through here again with the
        // answer. The producers may speak for it, and then its page needs no adding. arrive.ts `asksStandingFirst`.)
        const first = asksStandingFirst({ listed: storeKnown.has(app), offered: menuOffers(app), standing: standings.get(app) });
        if (storeKnown.has(app) && !first) {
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
        // NOT IN THE STORE AT ALL (or listed, and asked about first: above). WHERE THE ACCOUNT STANDS is asked of the
        // chain, once per account (a few times where it cannot be asked): ONE OF THE NETWORK'S OWN PAGES (the
        // producers speak for its account: arrive.ts `isNetworksOwn`) is framed, through here again. Any other
        // account's site gets a line saying so and a link to a tab of its own: no frame, nothing told, nothing kept.
        // A name no account has gets the line that says that and no press (nothing is there to open). If the chain
        // still cannot be asked, the line says so, concludes nothing, and its press asks again. (arrive.ts `StrayKind`.)
        const exists = standings.get(app)?.there;
        if (first && !accountAsking.want(app, { path: route, push, ...(asker ? { asker } : {}), ...(how ? { how } : {}) })) return;
        if (first) {
            // (Nothing of the app in front stays meanwhile, as when the line is drawn at once; a line about this very
            // account, whose press asked again, stays until the answer.)
            carried = undefined;
            if (stray && stray.app !== app) stray = undefined;
            active = undefined;
            drawDesktop();
            draw();
            const as = who;
            let asks = 0;
            // (ONE ASKING, whoever else wants the answer meanwhile: `standingFlights`.)
            return void standingFlights.ask(app, () => askTillAnswered(
                () => (asks++, roles.standingOf(app)),
                () => who === as && accountAsking.waits(app) && asks < STORE_ASKS,
                (asked) => new Promise((go) => window.setTimeout(go, nextWait(asked - 1))),
            )).then((said) => {
                if (who !== as) return;
                const wanted = accountAsking.take(app);
                if (said) standings.set(app, said.answer);
                // (WHERE THE ACCOUNT STANDS IS KEPT NOW: what waited for it is decided. `settle`.)
                if (said) settle();
                // (Only if the person is still where they asked from: no app in front, or the line about this very account.)
                if (!wanted || active || (stray && stray.app !== app)) return;
                // (One of the network's own pages: framed, as it was asked for.)
                if (mayShow(app)) return show(app, wanted.path, wanted.push, wanted.asker, wanted.how);
                // (ANSWERED, AND NOT ONE, for an app the store lists: its page in the store, through here again, as
                // for any listed app. Where the chain could not be asked nothing is concluded, for it as for any
                // account: the line that says so, and no frame. arrive.ts `unframedGets`.)
                const gets = unframedGets({ listed: storeKnown.has(app) }, said?.answer);
                if (gets === "store") return show(app, wanted.path, wanted.push, wanted.asker, wanted.how);
                carried = undefined;
                stray = { app, path: wanted.path, kind: gets };
                drawDesktop();
                draw();
            });
        }
        carried = undefined;
        stray = { app, path: route, kind: strayKindOf(exists) };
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
    if (offer && app !== offer.askerApp) offer = undefined;
    // ANOTHER APP'S PAGE BROUGHT THIS ONE FORWARD: the dock says so under the bar, with the way back (opened.ts).
    // (The place the asker is at NOW is the place "Back" returns to.)
    openedBy = openedAfter(openedBy, active, app, asker ? { app: asker, at: desk.routes[asker] ?? "/" } : undefined);
    active = app;
    const url = placeOf(app, route);
    const before = `${location.pathname}${location.search}${location.hash}`;
    if (push && url !== before) {
        history.pushState(null, "", url);
        // ("Account & keys": the place the person was at, for the way back if its keys are not in the frame. `keysToTab`.)
        if (keys) keysFrom = before;
    }
    opened(desk, app, route);
    // (While this device's supervisor is not entered as the dock's account: the app keeps its place and its address,
    // the dock's note is over it, and no page is loaded.)
    if (apart !== undefined) {
        save();
        return draw();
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
 * THE STORE'S PAGE, AND THE LINE'S OWN "Add to Home", TAKE NO PRESS FOR A MOMENT when the store's page comes up with
 * the dock's line at somebody else's bidding (an address, another app's page: arrive.ts `holdsPresses`): a page that
 * sent the person here chose the moment, and a press already on its way must not land on the store's "Add", nor on
 * "Add to Home". The stage's frames get no pointer meanwhile, and nor does that press of the line (dock.css
 * `body[data-carried-hold]`); it is drawn as not offered (`fillCarried`) and is not taken, from a key either
 * (arrive.ts `carriedPress`); and the store's frame is not handed the keyboard until it is over. The line is drawn
 * again when it is over: the press is offered from then on.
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
        drawCarried();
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
    offer = undefined;
    askedAt.clear();
    if (stray) {
        stray = undefined;
        drawDesktop();
    }
    // (Settings is at the dock's own address with a fragment: a press that goes to the dock's first page leaves it.)
    if (push && (location.pathname !== "/" || settingsAt(location.pathname, location.hash))) history.pushState(null, "", "/");
    draw();
    // THE DOCK'S OWN FIRST PAGE, and a welcome waited for it (the new account was taken where it was going first).
    // (NOT SETTINGS, which is shown through here too, at the dock's own address with a fragment: a press on
    // "Settings" opens Settings, and the welcome goes on waiting. desk.ts `waitingWelcomeFires`.)
    if (who && waitingWelcomeFires(desk.welcome, { settings: !!settingsAt(location.pathname, location.hash) })) stepWelcome();
};

// ---------------------------------------------------------------------
// Drawing. Everything here is the dock's own words, or an app's cut short and set as text.

const el = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Record<string, string> = {}, ...kids: (Node | string)[]) => {
    const made = document.createElement(tag);
    for (const [name, value] of Object.entries(attrs)) made.setAttribute(name, value);
    made.append(...kids);
    return made;
};

/** The icons the apps' own pages told the dock (desk.ts `isIcon`), kept for the next visit (by network: read in `filedBy`). */
let icons = readIcons(null);

/** An app's own icon where its page told one; otherwise the first letter of its name on a colour made from its account. */
const mark = (name: string, label: string, cls = "mark") => {
    // (The listing's own picture, where the app has one in the store; else what its page told the dock: desk.ts `markPicture`.)
    const icon = cls.startsWith("mark") ? markPicture(appOf(name) as App | undefined, icons, name) : undefined;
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
        image.src = icon;
        return image;
    }
    return letter();
};

/** An account's name as the dock says it, everywhere it says one: the mark in front, whole. ONE FUNCTION. */
const acct = (name: string) => el("span", { class: "acct" }, `@${name}`);

// ---------------------------------------------------------------------
// SETTINGS: a full frame of the dock's own on the stage (settings.ts; the rules: settings-core.ts). Never in the
// account's drop-down, which has one "Settings" row that opens it. THE ROWS ARE THE DOCK'S OWN, as they always were:
// what a press in them changes is written where it always was (`putSettings`), for the account in use.

/**
 * What the dock's address asks of Settings now: only for somebody signed in, on this device as themselves, with no app
 * in front and no welcome under way. (A welcome that only WAITS is not under way, and does not keep Settings down:
 * desk.ts `welcomeUnderWay`.)
 */
const settingsWanted = () => (who && apart === undefined && !active && !welcomeUnderWay(desk.welcome) ? settingsAt(location.pathname, location.hash) : undefined);

/** A section's rows, as the dock draws them now. */
const settingsRows = (section: SectionId | "role"): (Node | string)[] => {
    if (!who) return [];
    if (section === "role") return roleSettings(who);
    if (section === "general")
        return [
            appearanceRow(),
            el("div", { class: "rule" }),
            // (Installing the network on this device, where it is not, shown as it is done here; "Reload" in the installed app: pwa.ts.)
            ...pwa.rows("settings"),
            // (The web, the installed app, the desktop app: what each gives and whose word each takes. A document of its own: ways.ts.)
            el("a", { class: "item", id: "me-ways", href: "/ways.html" }, el("div", {}, `Ways to use ${networkLabel()}`, el("small", {}, "Web, installed, or the desktop app: what each gives"))),
            el("div", { class: "rule" }),
            el("button", { class: "item", type: "button", "data-do": "forget-places" }, el("div", {}, forgot ? "Forgotten" : "Forget where each app was", el("small", {}, "Each app then opens at its first page"))),
            synced ? el("p", { class: "said", id: "me-kept" }, "Kept in your files, sealed with your passkey: the same wherever you sign in.") : el("p", { class: "said", id: "me-kept" }, "Kept on this device, for ", acct(who), " only."),
            // (THE LAST CARD: erasing what this browser kept, for every account. It asks first; the supervisor's frame does it: erase-core.ts.)
            ...eraseRows(el, eraseModel.shown()),
        ];
    if (section === "apps") {
        // (The hosts each app may contact are the supervisor's list: read for the apps the dock has now.)
        hostLinesKept.due();
        // (Which apps may submit transactions in the background is the supervisor's list too, watched while Settings is up: `drawBackground`.)
        const switches = backgroundSwitches.now();
        // (And which apps may read the record of what this browser sent: its list as well. An app's switch for that
        // stands under its switch above where it has both, and in rows of its own where it has only this one.)
        const lines = signedSwitches.now();
        const named = (app: string) => ({ name: backgroundApp(app).name, mark: mark(app, appOf(app)?.name ?? app) });
        const rows = [
            ...reachRows(),
            ...mediaRows(),
            ...askRows(),
            ...hostRows(),
            ...(switches ? backgroundRows(el, switches.rows(), switches.said(), named, lines ? signedBeside(el, lines.lines(), lines.said(), named) : undefined) : []),
            ...(lines ? signedRows(el, lines.lines(), lines.said(), named, new Set(switches?.rows().map((row) => row.app))) : []),
        ];
        return rows.length
            ? rows
            : [
                  el(
                      "p",
                      { class: "said", id: "settings-apps-none" },
                      "Nothing to set yet. An app is listed here once it can reach you while closed, asks for the camera or microphone, contacts a host outside this network, asks to submit transactions in the background, or asks to see your activity.",
                  ),
              ];
    }
    const rows = keyRowsList();
    if (rows.length) return rows;
    // (Not said yet: the section keeps its place and says neither "none" nor that it failed.)
    const none = noDirectory ? "Apps on this network do not publish keys." : rows ? "You have not published a key in any app. An app publishes one when you first use it to write to somebody privately." : "\u00a0";
    return [el("p", { class: "said", id: "settings-keys-none" }, none)];
};

const settingsUi = settingsView(el, {
    shown: () => shownFor(settingsWanted() ?? { word: "" }, document.body.dataset.width === "narrow", rolePath.length > 0),
    rows: settingsRows,
    role: () => {
        const name = who ? roles.nameOf(inUse(who, rolePath)) : "";
        return { name: `Settings for you in ${name}`, about: `Only you see these, and only while you act as ${name}. Your own settings as @${who ?? ""} are separate` };
    },
    // ON A PHONE the list leads to a section and the section's row leads back: one entry of the tab's history each
    // way, so the browser's Back does what the row does. Wide, the list stands beside the section: choosing another
    // section is no step of the history, and Back leaves Settings.
    go: (section) => {
        const narrow = document.body.dataset.width === "narrow";
        if (!section) {
            if ((history.state as { settingsList?: boolean } | null)?.settingsList) return history.back();
            history.replaceState(null, "", settingsAddress());
        } else if (narrow) history.pushState({ settingsList: true }, "", settingsAddress(section));
        else history.replaceState(null, "", settingsAddress(section));
        draw();
    },
});
const settingsPage = ownPage(() => $("settings"));

/** "Settings" in the account's drop-down: the frame, at the dock's own address for it. An address only shows it (`draw`). */
const openSettingsPage = () => {
    if (!who || apart !== undefined) return;
    closePanel();
    endWelcome();
    roleCopied = false;
    forgot = false;
    if (!settingsAt(location.pathname, location.hash)) history.pushState(null, "", settingsAddress());
    showDesktop(false);
    $("settings").querySelector<HTMLElement>("#st-title, #st-top")?.focus({ preventScroll: true });
};

/**
 * THE DOCK'S LINE WHILE "ACCOUNT & KEYS" IS NOT YET SHOWN (desk.ts `keysLine`): "Opening Account & keys" with the
 * browser's own bar that moves, from the making of its frame until the page has answered, and while the tab is on its
 * way to that page's own keys; or, where the frame's page never answered, that it could not be opened here, with the
 * press that takes the tab to the same keys and the one that makes the frame anew. Every other app's place is as it
 * was: the stage's own ground while it loads. (Not drawn anew while it says the same: the bar goes on moving.)
 */
const drawKeysLine = () => {
    const line = $("opening");
    const words = who && apart === undefined ? keysLine({ inFront: active === KEYS_APP, going: keysGoing, cover: slots.get(KEYS_APP)?.cover, framed: frames.has(KEYS_APP) }) : undefined;
    line.hidden = !words;
    const is = words?.is ?? "";
    if (line.dataset.is === is) return;
    line.dataset.is = is;
    if (!words) return void line.replaceChildren();
    if (words.is === "opening") return void line.replaceChildren(el("p", {}, words.said), el("progress", { "aria-label": words.said }));
    line.replaceChildren(
        el("p", {}, words.said),
        el("div", { class: "row" }, el("button", { class: "press", type: "button", "data-do": "keys-tab" }, words.press), el("button", { class: "press quiet", type: "button", "data-do": "slot-again" }, words.again)),
    );
};

const draw = () => {
    const width = widthClass(window.innerWidth);
    document.body.dataset.width = width;
    document.body.dataset.signed = who ? "in" : "out";
    document.body.dataset.view = active ? "app" : "desktop";
    document.body.dataset.device = who && apart !== undefined ? "apart" : "";
    pwa.seen({ who, active, network: networkLabel() });
    // SETTINGS (settings.ts): up while the dock's own address says so, for somebody signed in with no app in front.
    if (settingsWanted() && !settingsPage.up) {
        settingsPage.put(settingsUi.mount);
        // (Its published keys: asked when Settings is opened, never at the dock's start.)
        readKeyRows(false);
    } else if (!settingsWanted()) settingsPage.take();
    settingsPage.show();
    // (The switches "Background transactions" are the supervisor's live list: watched while Settings is up for the person as themselves, let go of when it closes.)
    const switchesFor = settingsPage.up && who && apart === undefined && !rolePath.length ? who : undefined;
    backgroundSwitches.show(switchesFor);
    // (And the switches "Can see your activity", the supervisor's live list too. How long each row has been in view is counted from here: `signedRowsSeen`.)
    signedSwitches.show(switchesFor);
    signedRowsSeen();
    // (What was asked or said of erasing what this browser kept stays only while its section is in view: erase-core.ts `seen`.)
    eraseModel.seen(eraseInView());
    // (The open apps are listed by which was in front last: open-apps.ts.)
    opens.seen(active);
    drawTop();
    drawPanels();

    for (const [app, frame] of frames) frame.classList.toggle("on", app === active);
    tellShown();
    // (An app waits for the account's list to be read on a visit after the first, `show`: the stage is the dock's plain
    // ground for that moment, not the landing page. The reading has an end whatever it finds: grid.ts.)
    // (Nor while it is not known whether a welcome's step comes next, a new account's arrival: the plain ground, and
    // then the right page, never the landing page for a moment first. desk.ts `ownPagePaints`.)
    // (THE DOCK'S LINE ABOUT THE VERY APP THAT WAITS STAYS SHOWN, its "Try again" pressed: it says that it is asking.)
    $("desktop").hidden = !!active || !who || apart !== undefined || waitsPlain({ pending: !!pending && stray?.app !== pending.app, appsRead, listRead: listRead() }) || ownPagePaints({ welcome: welcomeKnown }) === "ground" || settingsPage.up;
    // (Of the landing page: the home screen, or the store's list behind its icon. And the launcher is told whether it is what the stage shows.)
    $("launcher-root").hidden = !launcherUp();
    $("store-screen").hidden = !who || !!stray || !storeUp;
    drawLauncher();
    // ("Add an app", the row under the home screen: shown with it, and as this device now knows things.)
    drawAddRow();
    // (A visitor with an app in front: the app's place, not the welcome.)
    // (And only for somebody KNOWN to be a visitor: not while who is signed in is still being asked.)
    $("welcome").hidden = !welcomeShown(knownWho(answered, who), !!active);
    drawCarried();
    drawOpened();

    const known = active ? appOf(active) : undefined;
    const title = active ? titles.get(active) : undefined;
    document.title = active ? `${known?.name ?? active}${title ? `: ${title}` : ""}` : settingsPage.up ? "Settings" : "Home";
    // What is on top of an app belongs to that app's place on the stage: shown only while it is in front.
    $("ask").hidden = !asking || asking.askerApp !== active;
    drawBar();
    $("bar").hidden = wanted ? wanted.app !== active : hostWanted ? hostWanted.app !== active : offer ? offer.askerApp !== active : !refused || refused.askerApp !== active;
    drawBackground();
    drawKeysLine();

    // An app whose page did not come up in its frame: said by the dock, over its place.
    // (Not "Account & keys": the dock's own line says that of it, with the way to the same keys. `drawKeysLine`.)
    const note = $("note");
    const mute = active !== undefined && active !== KEYS_APP && silent.has(active);
    const gone = active !== undefined && left.has(active);
    // (A VISITOR'S APP WHOSE FRAME HOLDS THE SIGN-IN PAGE, `signInAsked`: the dock speaks over its place at once.
    // `going`: the dock is taking them there. `told`: it is not, and says its line without waiting to hear nothing.)
    const frontFrame = active !== undefined ? frames.get(active) : undefined;
    const going = active !== undefined && sending === active;
    const told = !who && !going && !!frontFrame && atSignIn.has(frontFrame);
    // (THIS DEVICE CANNOT SIGN FOR THE ACCOUNT, said of a call of the app in front after the tab was taken to the
    // passkey for it once: the dock's note is over that app, key-round.ts.)
    const keyAsk = who && active !== undefined ? keys.note() : undefined;
    note.hidden = !mute && !gone && !going && !told;
    // (THE COVER: the dock's own ground over the whole place of an app nothing of whose frame may be shown; the
    // note is on it. The frame under it is not drawn and takes no press, and this is what a press there meets.)
    $("cover").hidden = !mute && !gone && !going && !told;
    // (And while the tab is on its way to the keys' own page, `keysToTab`: nothing under the dock's line takes a press.)
    if (keysGoing) $("cover").hidden = false;
    // THIS DEVICE'S SUPERVISOR IS NOT ENTERED AS THE DOCK'S ACCOUNT: said over the whole stage, whichever app or
    // none is in front, with the press that makes it so. Nothing else is offered there meanwhile.
    if (who && apart !== undefined) {
        // (On its way through the sign-in page by itself, `returning`: no line explains it.)
        if (returning) return;
        const words = partedNote(who, apart);
        note.hidden = false;
        note.replaceChildren(
            ...noteLines(words).map((line) => el("p", line.hint ? { class: "hint" } : {}, line.text)),
            el("div", { class: "row" }, ...words.presses.map((press, i) => el("button", { class: `press${i ? " quiet" : ""}`, "data-continue": press.account }, press.label)), el("button", { class: "press quiet", "data-do": "sign-out" }, "Sign out")),
        );
        return;
    }
    // THIS DEVICE CANNOT SIGN FOR THE ACCOUNT (key-round.ts): the reason, in the supervisor's two cases, and THE ONE
    // PRESS that takes the tab to the passkey and back to this place. Nothing of the app's page is offered under it:
    // what the person would do there next fails the same way. It comes down when this device signs again.
    if (keyAsk && keyAsk.app === active && who) {
        const words = keyNote(who, keyAsk.why);
        note.hidden = false;
        $("cover").hidden = false;
        note.replaceChildren(el("p", {}, words.said), el("div", { class: "row" }, el("button", { class: "press", type: "button", "data-do": "key-round" }, words.press)));
        return;
    }
    // THE DOCK IS TAKING A VISITOR TO SIGN IN (`sendVisitor`): it says that, and nothing else, until the tab leaves.
    if (going && active) {
        const words = sendingWords(known?.name ?? active);
        note.replaceChildren(el("p", {}, words.said), el("p", { class: "hint" }, words.hint));
        return;
    }
    // THE APP'S PAGE DID NOT COME UP HERE: said in words, with the one thing that works. There is no button for a
    // round: none exists any more, and one that led back to the same thing never helped. Where this browser does
    // not say which page asks (desk.ts `whyNotShown`), that is said, because the person can change it.
    // THE APP'S PAGE WENT ELSEWHERE after it had come up (slot.ts `left`): said, with the press that loads the app
    // anew at the place the dock last had of it. What the frame holds now is not shown and not named: the dock
    // does not know it.
    if (gone && active) {
        const words = leftWords(known?.name ?? active);
        note.replaceChildren(el("p", {}, words.said), el("div", { class: "row" }, el("button", { class: "press", type: "button", "data-do": "slot-reload" }, words.press)));
    }
    // A VISITOR, and the app's page is not shown: it said no hello (it did not come up), or the node sent it to the
    // sign-in page and they were taken from this place already (`told`). Said, and the one call to sign in is the
    // bar's own: no second one here.
    if ((mute || told) && active && !who) {
        const words = visitorWords(known?.name ?? active);
        note.replaceChildren(el("p", {}, words.said), el("p", { class: "hint" }, words.hint));
        return;
    }
    if (mute && active) {
        const name = known?.name ?? active;
        const why = whyNotShown({ saidWhoAsked: $<HTMLIFrameElement>("opener").contentWindow?.saidWhoAsked });
        // (No link to the app's own host: an app the dock lists opens in the dock or not at all. What the dock knows of the
        // cause is behind "Details", and the one press makes the frame anew: arrive.ts `mutedWords`.)
        const words = mutedWords(name, why, HELLO_WAIT_MS);
        // ("Remove from Home", the second press: an account added by its name may have no page that comes up in a
        // frame. Where it cannot be removed now it is drawn as not offered, the button's own `disabled`, and the
        // reason is said under the presses. arrive.ts `mutedRemove`.)
        const remove = noteRemove(active, why);
        const presses = [
            ...(words.press ? [el("button", { class: "press", type: "button", "data-do": "slot-again" }, words.press)] : []),
            ...(remove ? [el("button", { class: "press quiet", type: "button", id: "note-remove", "data-do": "note-remove", ...(remove.cant === undefined ? {} : { disabled: "" }) }, remove.press)] : []),
        ];
        note.replaceChildren(
            el("p", {}, words.said),
            ...(words.details ? [el("details", { id: "note-details" }, el("summary", {}, words.details.summary), el("span", {}, words.details.text))] : []),
            ...(presses.length ? [el("div", { class: "row" }, ...presses)] : []),
            ...(remove?.cant === undefined ? [] : [el("p", { class: "hint", id: "note-remove-why" }, remove.cant)]),
        );
    }
};

/**
 * THE ACCOUNT'S KEYS WERE NOT PUBLISHED with something the person did (the supervisor's word, by the carrier): said
 * once in the dock's own corner, with why and what happens next, until they press OK or the keys ride. Nothing of
 * an app's page is covered.
 */
let unpublished: string | undefined;
const fillUnpublished = () => {
    const line = $("unpublished");
    const on = !!who && unpublished !== undefined;
    line.hidden = !on;
    if (!on) return void line.replaceChildren();
    const words = unpublishedWords(unpublished!);
    line.dataset.why = unpublished!;
    line.replaceChildren(el("p", {}, el("b", {}, words.said), " ", words.hint), el("button", { class: "press quiet", type: "button", "data-do": "unpublished-ok" }, words.ok));
};
/** (Not drawn again under a press that is on its way in it: once the press is over, press-hold.ts.) */
const pressUnpublished = pressHold($("unpublished"), window, fillUnpublished);
const drawUnpublished = () => pressUnpublished.draw();

/**
 * "<A> OPENED <B>" (opened.ts): the dock's own row UNDER THE BAR while B is in front, with "Back" and a close. The
 * stage starts under it, whatever its height: nothing of B's page is covered. Not in the bar, and not in B's frame.
 */
const fillOpened = () => {
    const line = $("opened");
    // (Up only while the app it is about is in front: any way of leaving that app ends it.)
    openedBy = openedStill(openedBy, active);
    const on = !!openedBy && apart === undefined;
    line.hidden = !on;
    document.body.toggleAttribute("data-opened", on);
    if (!on || !openedBy) {
        delete line.dataset.said;
        return void line.replaceChildren();
    }
    const words = openedWords(openedBy, (app) => appOf(app)?.name ?? "");
    const key = JSON.stringify(words);
    if (line.dataset.said !== key) {
        line.dataset.said = key;
        line.replaceChildren(
            el("p", { class: "grow", id: "opened-said" }, words.said),
            el("button", { class: "press quiet", type: "button", id: "opened-back", "data-do": OPENED_BACK }, words.back),
            el("button", { class: "opened-x", type: "button", id: "opened-close", "data-do": OPENED_CLOSE, "aria-label": words.closeLabel, title: words.closeLabel }, words.close),
        );
    }
    document.body.style.setProperty("--opened-h", `${line.offsetHeight}px`);
};
/** (Not drawn again under a press that is on its way in it: once the press is over, press-hold.ts.) */
const pressOpened = pressHold($("opened"), window, fillOpened);
const drawOpened = () => pressOpened.draw();

/**
 * THE DOCK'S LINE OVER THE STORE'S PAGE while a place is kept (`carried`): which app, that nothing of it has been
 * loaded, and WHERE IT WOULD OPEN, as text (arrive.ts `carriedWords`). Under the bar, the dock's own; the stage is
 * moved down by its height, so that nothing of the store's page is under it. THE DECIDING IS THE PERSON'S PRESS:
 * "Add to Home", the dock's own, in this line (arrive.ts `carriedAdd`), or the store's page's own "Add"; "Not now"
 * lets the place go and leaves the person in the store.
 */
const fillCarried = () => {
    const line = $("carried");
    const on = !!who && !!carried && active === STORE_APP && apart === undefined;
    line.hidden = !on;
    document.body.toggleAttribute("data-carried", on);
    if (!on || !carried) {
        // (Nothing of what it showed is kept: the same words, when the line comes up again, are drawn again.)
        delete line.dataset.said;
        delete line.dataset.offers;
        return void line.replaceChildren();
    }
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
        // (WHERE IT WOULD OPEN is behind "Details", closed until asked for. The stage is moved again when it opens.)
        const details = el("details", {}, el("summary", {}, words.details), el("span", {}, words.then, " ", el("code", { id: "carried-where" }, words.where), words.hidden, words.after));
        details.addEventListener("toggle", () => document.body.style.setProperty("--carried-h", `${line.offsetHeight}px`));
        // (The line is put anew: so is its press, below.)
        delete line.dataset.offers;
        line.replaceChildren(el("p", { class: "grow" }, el("b", {}, words.said), " ", details), el("button", { class: "press quiet", type: "button", "data-do": "carried-no" }, words.no));
    }
    // "ADD TO HOME", THE DOCK'S OWN PRESS, before "Not now" (`lineAdd`). Where the app cannot be added now it is drawn
    // as not offered, the button's own `disabled`, and the reason is said before the presses. While the line is held
    // (`holdCarried`) it is drawn as not offered too, and nothing is said of that: as the bar's question draws its
    // answers. THE DOCK NEVER HANDS IT THE FOCUS, and the line is no form: no key that arrives with the tab presses it.
    // (Under a key of its own, `offers`: what the press shows changes without the sentence being drawn again, so
    // "Details" stays as the person left it. The key's name is none that the dock's press handler looks for.)
    const add = lineAdd(carried.app);
    const held = carriedHeld !== 0;
    const offers = JSON.stringify([add ?? null, held]);
    if (line.dataset.offers !== offers) {
        line.dataset.offers = offers;
        line.querySelector("#carried-add")?.remove();
        line.querySelector("#carried-add-why")?.remove();
        if (add) {
            const no = line.querySelector('[data-do="carried-no"]');
            if (add.cant !== undefined) no?.before(el("p", { class: "hint", id: "carried-add-why" }, add.cant));
            no?.before(el("button", { class: "press", type: "button", id: "carried-add", "data-do": "carried-add", "aria-label": add.label, ...(add.cant === undefined && !held ? {} : { disabled: "" }) }, add.press));
        }
    }
    document.body.style.setProperty("--carried-h", `${line.offsetHeight}px`);
};
/** (Not drawn again under a press that is on its way in it: once the press is over, press-hold.ts.) */
const pressCarried = pressHold($("carried"), window, fillCarried);
const drawCarried = () => pressCarried.draw();

// ---------------------------------------------------------------------
// THE LANDING PAGE: the dock's own page, not a frame. What the stage shows
// when no app is in front, and where the welcome ends: THE ACCOUNT'S APPS
// AS A HOME SCREEN (`drawLauncher`; launcher.tsx). Icons on screens that
// are swiped, folders, and a mode in which the icons are moved; each icon
// is an app of `apps` (the dock's list: the account's own, grid.ts) with
// its picture, its name, and the one line the list says of it as its
// tip. Nothing is said of an app that the list does not say.

// ---------------------------------------------------------------------
// THE STORE (README, decision 36). On a network that has the app store the
// landing page is two things: THE ACCOUNT'S OWN APPS (its own list, one of
// its settings: grid.ts), the home screen; and, BEHIND THE STORE'S ICON
// there, a screen of its own with the way back: THE STORE'S LIST to find
// more in. The featured apps, the store's categories, and the apps whose
// name starts with what is typed, each with its picture, its name, its one
// line and Add (or Open, for one the account has). An app's name there
// opens ITS PAGE IN THE STORE (the store's own page, in a frame like any
// app's), where its description and pictures are.
//
// EVERYTHING IS ASKED OF THE STORE'S OWN CLIENT PLUGIN, on a channel the
// dock opens as that app's view (the dock's hooks, decision 17): the dock holds
// no token, asks no app's host as the account, and shows only what the
// store itself answers. ADD IS NOT THE STORE'S: it puts the app at the end
// of the account's own list, one write of its settings (`addApp`), and the
// store is told nothing of it.

/** THE STORE'S LIST IS UP: the screen behind the store's icon on the landing page. This visit's: nothing keeps it. */
let storeUp = false;
/** What is typed in the store's search field. */
let sought = "";
/** The store's categories (asked once), the one chosen ("": all), the featured apps, and the list as last answered. */
let categories: string[] = [];
let category = "";
let featured: StoreCard[] = [];
let listed: StoreCard[] | undefined;
let listedMore = false;
/** Why the store's list could not be read, in its watch's words; undefined: it was (or has not answered yet). */
let storeCant: string | undefined;
/** The store's list and its featured apps, as watched since they were last asked for (only the newest asking's answer is shown): the way to stop each. */
let listWatch: (() => void) | undefined;
let featuredWatch: (() => void) | undefined;
/** Where the last thing a watch of the store's handed is a failure, the way to open it again ("Try again", or the host saying it is connected again). */
let listAgain: (() => void) | undefined;
let featuredAgain: (() => void) | undefined;
let listSoon: ReturnType<typeof setTimeout> | undefined;

const noteCards = (cards: readonly StoreCard[]) => {
    let mine = false;
    for (const card of cards) {
        const named = namedOf(card, who);
        if (!named) continue;
        storeKnown.set(named.app, named);
        mine ||= list.has(named.app);
    }
    // (An app of the account's own list is called by its listing's name from here on: the home screen shows it so.)
    if (mine) {
        takeList();
        drawLauncher();
    }
    // (The store has named the app the balance is asked of: it is watched from now on, where the figures are shown
    // already and the fuel has named its token. The chain is not asked here: the store's answers are no reason to.)
    if (figuresShown) openMoney();
    // (The store has named the app that bills: its row of the account's panel is a link from now on. `fuelRows`)
    if (figuresShown && cards.some((card) => card.account === fuelApp())) drawPanels();
};

/**
 * WHAT IS ON TOP OF THE STAGE FOR AN APP WHOSE FRAME GOES, OR WAS OPENED FOR IT, GOES FIRST (`gone`: whether an app is
 * one of those): an approval page it asked for or was asked for (ended with nothing decided), a window of another
 * network (closed) and the question that would open one (refused), and its question about another site (taken down,
 * and nothing kept of it: nobody refused). For an app that left the account's list and for one the person closed alike.
 */
const dropOnTop = (gone: (app: string) => boolean) => {
    if (asking && (gone(asking.app) || gone(asking.askerApp))) endAsking(true);
    if ((wanted && gone(wanted.app)) || (outside && gone(outside.app))) closeOutside();
    if (hostWanted && gone(hostWanted.app)) dropHost();
};

/**
 * WHAT GOES NOW, by what the dock keeps and what it knows (what-goes.ts `whatGoes`, where the rule is tested without a
 * page; gofractally/psibase#3428): the blocks, the bar's offer and line, what the desk keeps, the frames, and what is
 * on top of the stage. ONLY WHAT THE DOCK KNOWS IT MAY NOT FRAME; what it does not know of yet stays until its answer
 * is kept (`settle`). AND WHAT THE ACCOUNT ALLOWED AN APP THAT IS NOT IN ITS LIST (gofractally/psibase#3494).
 */
const goesNow = (): Goes =>
    whatGoes(
        {
            // (THE LIST IS THE ACCOUNT'S OWN, grid.ts: "said" once it is read, `listRead`; until then it is this
            // device's copy, from which nothing of a block, the offer or the bar's line is concluded.)
            storeSaid: listRead(),
            ...dropped.named(settings?.get()),
            offer: offer?.askerApp,
            refused,
            open: desk.open,
            places: Object.keys(desk.routes),
            loaded: [...frames.keys()],
            front: active,
            onTop: [asking?.app, asking?.askerApp, wanted?.app, outside?.app, hostWanted?.app].filter((app): app is string => app !== undefined),
        },
        knownNow(),
    );
/**
 * AN ANSWER THAT WAS NOT THERE IS KEPT NOW (the accounts service said the auth service of the account in use; the
 * frame confirmed the stack; the chain said where an account stands): WHAT WAITED FOR IT IS DECIDED. The places that
 * take away run again, by what is known now. Nothing runs on a clock, and nothing is asked for it here. Before the
 * account's list is read there is nothing to decide: the first settling of `start` does it. AND WHILE THE LIST IS
 * ONLY THIS DEVICE'S COPY (`listRead`: a role just entered or left has other settings, read anew) NOTHING IS TAKEN
 * AWAY FOR IT: `listSaid` decides it all when the list is read.
 */
const settle = () => {
    if (!who || !appsRead || !listRead()) return;
    const goes = goesNow();
    if (!goes.frames.length && !goes.desk.length && !goes.front && !goes.blocks.length && !goes.offer && !goes.refused) return;
    dropGone();
    if (refused && goesNow().refused) refused = undefined;
    dropAppSettings();
    drawDesktop();
    draw();
};

/**
 * NOTHING OF AN APP THAT LEFT THE ACCOUNT'S LIST STAYS LOADED (what is known of the list just changed: `listSaid`).
 * The person removed it (here, or on another device: the settings file said so), or it was kept open from before by
 * this device's stale copy of the list. Its frame is taken away at once (the page stops; its channels to the supervisor
 * are closed: `forget`), with what was on top of it or opened for it (`dropOnTop`), and the desk keeps nothing of
 * it. IF IT WAS IN FRONT the person is where an address naming it would bring them now: through `show`, so the
 * store's page of it (or the dock's plain line).
 *
 * WHAT GOES IS `whatGoes`' TO SAY (`goesNow`), AND NOTHING GOES ON "NOT KNOWN": the desk keeps the place of an app
 * the dock does not know of yet, and a frame is taken where the reason it was made by is known to be gone. (Such a
 * frame may go while its place stays: in front, it is asked for again through `show`, which waits for the answer.)
 */
const dropGone = () => {
    const goes = goesNow();
    const front = active !== undefined && goes.front ? { app: active, path: desk.routes[active] } : undefined;
    if (!goes.frames.length && !goes.desk.length && !front) return;
    dropOnTop((app) => goes.onTop.includes(app));
    for (const app of goes.desk) closed(desk, app);
    // (The frame, and every record of the page: the one function a close uses too, open-apps.ts.)
    for (const app of goes.frames) opens.drop(app);
    save();
    if (front) {
        active = undefined;
        // (A page of the network's own that did not come up, `slotIs`: it was framed without being in the list, so
        // the line over its page in the store does not say that it left the list. arrive.ts `Carried`, "silent".)
        show(front.app, front.path, false, undefined, silentOwn.has(front.app) ? "silent" : "removed");
    }
};

/**
 * THE HOME SCREEN IS SHOWN, by the person's own doing (the panel's "Home"; the close of the app in front): a welcome
 * they were in is over, and the store's list, where it was up, is put away.
 */
const goHome = () => {
    endWelcome();
    if (active) dropWelcomePage(active);
    save();
    storeUp = false;
    drawDesktop();
    showDesktop(true);
};

/**
 * THE ACCOUNT'S OWN LIST, AS IT IS KNOWN NOW (grid.ts). Nothing here asks for it and nothing runs on a clock: the
 * list is one of the account's settings, and this is told whenever what is known of it changes: the first reading of
 * the settings file ended (`syncSettings`), the file said otherwise than this device had (another device added or
 * removed an app), or the person added or removed one here (`takeSettings`: the settings' own word of a change).
 * `listKnown`: what the start does with a list that is known (`start`, `known`: what an address asked for and waited
 * with is shown), each time it is: a role entered or left has other settings, and their list is read anew.
 */
let listKnown: (() => void) | undefined;
/** What is known of the account's list changed: the dock's apps are that list. */
const listSaid = () => {
    takeList();
    // (Which of the account's apps may reach it while closed: the dock is present for those.)
    peer.sync();
    // WHILE THE LIST IS ONLY THIS DEVICE'S COPY IT IS DRAWN, AND NOTHING ELSE FOLLOWS FROM IT: no frame is taken away
    // for it, nothing kept is dropped, and nothing that waits for the list is shown.
    // (The desktop's lists are the home screen and the store's own: there Add becomes Open.)
    if (!listRead()) {
        // (THE CHAIN COULD NOT BE ASKED which apps the network starts an account with: an app that waited for the
        // list gets the dock's line saying so, and the start goes on, so that the dock's own page is not left plain.)
        const unasked = list.state() === "unasked";
        if (unasked) pendingUnasked();
        drawDesktop();
        draw();
        return void (unasked && listKnown?.());
    }
    dropGone();
    // (The app an approval was refused for is installed now, or the app that asked is gone: nothing to say.)
    if (refused && goesNow().refused) refused = undefined;
    dropAppSettings();
    // (A BLOCK ON AN APP OUTSIDE THE LIST waits for the chain's word on its account, which nobody else asks for: the
    // dock asks now, once for an app and a load. No block outside the list, no request. what-goes.ts `blockAsker`.)
    void blocksAsked.run(Object.keys(asksNow() ?? {}));
    drawDesktop();
    draw();
    // THE APP A PLACE WAS KEPT FOR IS NOW IN THE ACCOUNT'S LIST (the person added it): the dock goes on to where
    // they were going. Its own record against the account's own list; nothing a page said.
    const on = carried;
    if (mayGoOn(on, { who, active, inDock })) {
        carried = undefined;
        show(on.app, on.path, true);
    }
    listKnown?.();
};

/**
 * THE NETWORK'S STARTING GRID IS ASKED OF THE CHAIN (roles-hooks.ts `startingGrid`: of the names every client of
 * this tree calls an app, the accounts the producers speak for), where the settings in use hold no list of the
 * account's own and the chain has not answered since this page was loaded (grid.ts `wantsStart`). ONE ASKING AT A
 * TIME; a few times where it cannot be asked, then the list says so (grid.ts "unasked") and NOTHING ASKS AGAIN BY A
 * CLOCK: the person's "Try again" does, an app they open does, and the page's own host saying that it is connected
 * again does (`onHostState`). The answer is the network's: nothing of it is written anywhere for the account.
 */
let startAsking: string | undefined;
const askStart = () => {
    const as = who;
    if (!as || startAsking === as || !list.wantsStart()) return;
    startAsking = as;
    list.asking();
    let asks = 0;
    void askTillAnswered(
        () => (asks++, roles.startingGrid(CANDIDATES.map((named) => named.app))),
        () => who === as && asks < STORE_ASKS,
        (asked) => new Promise((go) => window.setTimeout(go, nextWait(asked - 1))),
    ).then((said) => {
        if (startAsking === as) startAsking = undefined;
        if (who !== as) return;
        if (said) list.started(said.answer);
        else list.unasked();
    });
};
/**
 * THE CHAIN COULD NOT BE ASKED FOR THE STARTING GRID, AND AN APP WAITS FOR THE LIST (`pending`: an address named it,
 * or the person pressed its icon): the dock's line says that the network could not be asked about it, and its one
 * press asks again (arrive.ts `strayWords`, "unread"; `show` asks for the starting grid again). No frame, and
 * nothing concluded: whether it is one of the account's apps is not known.
 */
const pendingUnasked = () => {
    if (!who || !pending) return;
    const { app, path, asker } = pending;
    pending = undefined;
    // (Only where the person is still where it was asked from, as an answer is acted on: `known`.)
    if (asker && active !== asker) return;
    carried = undefined;
    stray = { app, path: path ?? desk.routes[app] ?? "/", kind: "unread" };
    active = undefined;
};

/** The store's categories, a constant of the store's: read once, and again only where they could not be read (with the store's "Try again", or the next thing asked of it). */
const readCategories = () => {
    const as = who;
    if (!as || categories.length) return;
    void hooks.categories().then(
        (answer) => who === as && ((categories = answer), drawStore()),
        () => undefined,
    );
};
/** The store's list for what is chosen and typed, and (once) its categories and featured apps. */
const readStore = () => {
    const as = who;
    if (!as || !carry) return;
    listWatch?.();
    listWatch = hooks.apps(
        category,
        searchOf(sought),
    )((now) => {
        if (who !== as) return;
        listAgain = now.error?.retry;
        if (now.error) {
            storeCant = now.error.reason;
            console.warn("home: the app store's list could not be read:", now.error.reason);
            return drawStore();
        }
        if (!now.data) return;
        noteCards(now.data.cards);
        listed = now.data.cards;
        listedMore = now.data.more;
        storeCant = undefined;
        drawStore();
    });
    // (The categories are a constant of the store's: read once. The featured apps are watched once for the account.)
    readCategories();
    featuredWatch ??= hooks.featured((now) => {
        if (who !== as) return;
        featuredAgain = now.error?.retry;
        if (!now.data) return;
        featured = now.data;
        noteCards(featured);
        drawStore();
    });
};

/**
 * Add: THE APP IS AT THE END OF THE ACCOUNT'S OWN LIST from here on. One of the account's settings, kept as every
 * setting is (`putSettings`: on this device at once, then one write of the account's file); the home screen and the
 * store's row follow the list (`listSaid`). Only once the list is known: a press is never added to a copy.
 * THE ACCOUNT'S FIRST "Add" OR "Remove" MAKES THE LIST ITS OWN: until then it had the network's starting grid, and
 * what is written is that grid as it is now with the one change. From then on an app the network gains is not put
 * on this account's home screen by itself. SO A FIRST LIST IS WRITTEN ONLY WHERE THIS DEVICE HAS SEEN WHAT THE
 * ACCOUNT'S FILE HOLDS (`mayAddRemove`): a file that could not be read may hold a list made on another device.
 */
const addApp = (app: string) => {
    if (!who || !mayAddRemove() || !isApp(app)) return;
    // (The list with it at its end, and nothing else: grid.ts `added`.)
    putSettings(added(list.names(), app));
};
/**
 * Remove, THE PERSON'S OWN PRESS: the home screen's (`drawLauncher`), and "Remove from Home" on the dock's note over
 * an app that cannot open inside this page (arrive.ts `mutedRemove`). ONE WRITE FOR BOTH. Answers whether it was
 * written: not where the list is not known, or where it would be a first list while the account's file could not be
 * read (`mayAddRemove`).
 */
const removeApp = (app: string): boolean => {
    if (!who || !mayAddRemove()) return false;
    // (The list without it, AND NOTHING THE ACCOUNT GAVE THAT APP IS LEFT: "may reach you when closed", the camera
    // and microphone and its block go in this one write, grid.ts `removed`. Kept as every setting is; the home
    // screen follows the list, `listSaid`. MADE FROM THE SETTINGS AS THEY HOLD NOW, `settingsNow`: made from the
    // settings themselves, this write would put back what was dropped on this device for another app.)
    putSettings(removed(settingsNow(), list.names(), app));
    return true;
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
        ...(mine
            ? [el("a", { class: "app-open", href: address(card.account, desk.routes[card.account] ?? "/"), "data-open": card.account, "aria-label": `Open ${name}` }, "Open")]
            : // (With no network nothing can be added: the press is not offered. The row stays, as last seen. The row
              // is the store's: nor while the store's own host is not connected. Nor while the account's list is
              // only this device's copy: a press is never added to a copy. Nor a first list while the account's
              // file could not be read: `mayAddRemove`.)
              link.dark(STORE_APP) || !mayAddRemove()
              ? []
              : // (A list that is full takes no more, and the press says so.)
                [el("button", { class: "app-open app-add", type: "button", "data-add": card.account, "aria-label": `Add ${name} to your apps`, ...(list.names().length >= MAX_APPS ? { disabled: "", title: "Your home screen is full" } : {}) }, "Add")]),
    );
};

/**
 * THE LISTS OF THE DESKTOP (the account's apps, the store's): each is put anew whenever it is drawn, but NOT UNDER A
 * PRESS THAT IS ON ITS WAY inside it: then what it is to hold waits until the press is over (press-hold.ts).
 */
const listPuts = new Map<string, { hold: PressHold; next: Node[] }>();
const putList = (id: string, nodes: Node[]) => {
    let list = listPuts.get(id);
    if (!list) {
        const made = { next: nodes, hold: pressHold($(id), window, () => $(id).replaceChildren(...made.next)) };
        listPuts.set(id, (list = made));
    }
    list.next = nodes;
    list.hold.draw();
};

const drawStore = () => {
    if (!who || stray) return;
    const searching = !!searchOf(sought) || !!category;
    putList("store-cats", [
        ...(categories.length
            ? [el("button", { class: `chip${category ? "" : " on"}`, type: "button", "data-cat": "", "aria-pressed": String(!category) }, "All"), ...categories.map((c) => el("button", { class: `chip${category === c ? " on" : ""}`, type: "button", "data-cat": c, "aria-pressed": String(category === c) }, categoryLabel(c)))]
            : []),
    ]);
    // (Featured: the network's own choice, shown first while nothing is being looked for. Then the list, without them.)
    const first = searching ? [] : featured;
    const rest = (listed ?? []).filter((card) => !first.some((f) => f.account === card.account));
    putList("store-featured", first.map(storeRow));
    $("store-featured-head").hidden = !first.length;
    // (The list could not be read, and the host is connected: its reason and the one press, in the list's own place.)
    const cant = placeShows(storeCant, link.dark(STORE_APP)) === "cant";
    putList("store-list", cant ? [cantRow(CANT.store, "store")] : rest.map(storeRow));
    const said = $("store-said");
    said.textContent = cant ? "" : (listed === undefined ? "…" : !rest.length && !first.length ? (searching ? "No app in the store matches." : "The store has no apps yet.") : listedMore ? "More apps are in the App Store." : "");
    said.hidden = !said.textContent;
};

/**
 * THE ACCOUNT'S APPS AS A HOME SCREEN (launcher.tsx, in `#launcher-root`). WHAT IT SHOWS is `apps`, the account's
 * own list (`listSaid`): an app added or removed, here or on another device, comes or goes by itself, at the end of
 * the last page or out of its place; and THE WAY TO THE STORE, an icon like any other, which has no "Remove".
 *
 * THE ORDER IS THE PERSON'S, one of the account's settings (`HomeSettings.launcher`): the launcher hands it back ONCE
 * when the person is done arranging (never per move, and never for what the list changed), and it is kept as
 * every setting of the dock's is (`putSettings`: on this device at once, then one write of the account's file, from
 * its fuel; nobody is asked). What another device wrote is taken when the file is read (`takeSettings`).
 * ARRANGING NEVER WRITES THE LIST: only "Add" and "Remove" do.
 *
 * "REMOVE" takes the app out of the account's own list, a setting like the order; offered once the list is known
 * (never on this device's copy of it; and where it would write the account's FIRST list, only where this device has
 * seen what the account's file holds: `mayAddRemove`). WITH NO NETWORK it is not offered, as "Add" is not: no network
 * is the page's own host not connected, and no other app's.
 */
const launcher = mountLauncher($("launcher-root"));
/** How many times the launcher handed a layout to be kept since this page was loaded (for a walk: `window.__home`). */
let launcherKept = 0;
/**
 * THE NETWORK COULD NOT BE ASKED WHICH APPS IT STARTS AN ACCOUNT WITH, AND THERE IS NONE TO SHOW (this device kept
 * none either): the reason and its one press stand in the home screen's place (`#tiles`). Only while the page's
 * host says it is connected: with no network the words on the bar say so (host-link.ts `networkWords`).
 */
const nothingToShow = () => placeShows(list.state() === "unasked" ? CANT.apps : undefined, link.dark(DOCK_APP)) === "cant" && !apps.length;
/** The launcher is what the landing page shows (not the line of an address that led nowhere, the store's list, or the reason there is no app to show). */
const launcherUp = () => !!who && !stray && !storeUp && !nothingToShow();
const drawLauncher = () => {
    putList("tiles", who && !stray && nothingToShow() ? [cantRow(CANT.apps, "apps")] : []);
    const as = who;
    if (!as) {
        storeUp = false;
        return launcher.clear();
    }
    // (An app's picture: the listing's own, where it has one in the store; else what its page told the dock. As `mark`.)
    const pictured = (app: App): App => {
        const icon = app.icon ?? icons[app.app];
        return icon ? { ...app, icon } : app;
    };
    const store = appOf(STORE_APP);
    launcher.draw(settingsStoreFor(as, rolePath), {
        // (NEVER ARRANGED, by somebody who had starred apps before: those first, in their starred order. Worked out
        // here each time, and nothing is written for it; once arranged, the layout kept rules. starred.ts.)
        apps: seeded([...apps, ...(store && !inDock(STORE_APP) ? [store] : [])].map(pictured), settings?.get()),
        kept: settings?.get().launcher,
        store: STORE_APP,
        offer: mayAddRemove(),
        shown: launcherUp() && !$("desktop").hidden,
        // (A key pressed while one of the bar's panels or another app's question is up is theirs.)
        hasKeys: () => !panel && !asking && !underBackground,
        onOpen: (app) => {
            if (who !== as) return;
            closePanel();
            if (app === STORE_APP) {
                storeUp = true;
                draw();
                return $("store-back").focus({ preventScroll: true });
            }
            // (The person went somewhere by themselves: a welcome they were in is over. A press on an app whose page
            // did not come up is the second try. As a press on any row of the dock's that opens an app.)
            endWelcome();
            tryAgain(app);
            show(app, undefined, true, undefined, "pressed");
        },
        onRemove: async (app) => {
            // (Once the launcher's own press is over: it has taken the icon from its place by then.)
            await Promise.resolve();
            // (Not removed, and the icon comes back: another account by now, or the list is not known, or it would be
            // a first list while the account's file could not be read. The one write: `removeApp`.)
            return who === as && removeApp(app);
        },
        onKeep: (layout) => {
            if (who !== as) return;
            // (What is kept is the arrangement, and nothing of the list: grid.ts `arranged`.)
            launcherKept += 1;
            putSettings(arranged(layout));
        },
    });
};
/** The landing page is the home screen again (the store's list is put away). */
const leaveStore = () => {
    if (!storeUp) return;
    storeUp = false;
    draw();
};

/**
 * "ADD AN APP" (add-field.ts): the dock's own row under the home screen. The person types an account's name and
 * presses "Add"; that press asks the chain whether there is such an account, and where there is, the account is at the
 * end of the account's own list (`addApp`). NOTHING BUT THE PERSON'S TYPING FILLS THE FIELD: what is mounted here hands
 * back `draw` and `clear` and nothing else, so nothing in this file can hand it a name or a press. EVERYTHING IT CAN
 * DO IS BELOW: ask where an account stands, add a name to the list, ask for the account's apps again. It opens no
 * page and makes no frame: the app is opened by the person, from the home screen.
 */
const addRow = mountAddField(
    { form: $<HTMLFormElement>(ADD_IDS.form), field: $<HTMLInputElement>(ADD_IDS.field), go: $<HTMLButtonElement>(ADD_IDS.go), said: $(ADD_IDS.said), again: $<HTMLButtonElement>(ADD_IDS.again) },
    {
        // (A name the list can hold, and that the chain's rule lets an account have: nothing is asked about another.)
        isAccount: (text) => isApp(text) && mayBeAccount(text, accountNumber),
        // WHERE THE ACCOUNT STANDS, the dock's own question of the chain through its own host (roles-hooks.ts
        // `standingOf`). ONE ASKING FOR A PRESS: where the chain cannot be asked the line says so, and the person's
        // next press is the "again"; no clock is set for it. A press joins an asking about the same account that is
        // still in the air (`standingFlights`: the same question, still open); A KEPT ANSWER IS NEVER USED IN ITS
        // PLACE. What is answered is kept where `show` keeps it (`standings`), and WHAT WAITS FOR THAT ACCOUNT'S
        // STANDING IS DECIDED THEN (`settle`, as wherever a standing is kept), by what is known at that moment, which
        // is before anything is added: a block on an app outside the list, or the bar's offer about it, goes where
        // the chain says that there is no such account, or one the producers do not speak for, and not at some later
        // event. Nothing is asked of the account's own host.
        standing: (account) => {
            const as = who;
            return standingFlights
                .ask(account, async () => {
                    try {
                        return { answer: await roles.standingOf(account) };
                    } catch {
                        return undefined;
                    }
                })
                .then((said) => {
                    if (who !== as || !said) return undefined;
                    standings.set(account, said.answer);
                    settle();
                    return said.answer.there ? "exists" : "none";
                });
        },
        has: (account) => list.has(account),
        full: () => list.names().length >= MAX_APPS,
        may: () => mayNow(),
        add: (account) => {
            // THE FIELD'S ADD FRAMES NOTHING AND GOES ON TO NOTHING. What the dock kept of where the person was going,
            // and a request that waits to show this very account, are let go BEFORE the write: the list's own word
            // (`listSaid`, `known`) then finds nothing to go on to.
            carried = undefined;
            if (pending?.app === account) pending = undefined;
            accountAsking.take(account);
            storeAsking.take(account);
            // (THE TAB'S ADDRESS NAMES THE VERY ACCOUNT ADDED, the dock's line about it showing: the address becomes
            // the landing page's, in place, and the line goes. The landing page shows the home screen with the new
            // icon; address and view agree. add-field.ts `addLands`.)
            if (addLands(parse(location.pathname), account)) history.replaceState(null, "", "/");
            if (stray?.app === account) stray = undefined;
            addApp(account);
            drawDesktop();
            draw();
        },
        // ("Try again", where the account's apps could not be loaded: its file is read again, and the starting grid asked for again.)
        again: () => {
            syncSettings();
            askStart();
        },
    },
);
/** The row is shown where the landing page shows the home screen (add-field.ts `addRowShown`), as this device now knows things. */
// (`cantInPlace` as `drawLauncher` reads it for the home screen's own row: nothing of the list is looked at while nobody is signed in.)
const drawAddRow = () => {
    $(ADD_IDS.form).hidden = !addRowShown({ signedIn: !!who, store: storeUp, cantInPlace: !!who && !stray && nothingToShow() });
    addRow.draw();
};

const drawDesktop = () => {
    // AN ADDRESS THAT NAMES AN ACCOUNT THAT IS NOT ONE OF THE APPS HERE: the person is told where the link leads, and
    // one press opens that exact address in a tab of its own, on the press. Its site is not shown in this page and
    // is told nothing. Where the store could not be asked, there is no link and the one press asks it again
    // (arrive.ts `strayWords`). It is all the landing page then shows.
    if (who && stray) {
        const words = strayWords(stray.app, `${stray.app}.${NETWORK}`, stray.kind, stray.again === true);
        // (The store could not be asked about the account the address names, and the host is connected: the dock's
        // notice dot, the account, and the short reason. Not connected: the line as it was, with no mark.)
        const cant = stray.kind === "unasked" && !stray.again && !link.dark(STORE_APP);
        $("lead").replaceChildren(
            cant ? el("span", { id: "stray" }, el("span", { class: "dot notice", "aria-hidden": "true" }), el("b", {}, stray.app), ` · ${CANT.store} `) : el("span", { id: "stray" }, words.line),
            ...(!words.press
                ? []
                : words.opens
                  ? // (THE ONE LINK OF THE DOCK'S TO AN ACCOUNT'S OWN ADDRESS: an account that is not an app. TO BE REVISITED when the node sends a top-level visit to such a host back into Home: it would then lead here again.)
                    [el("a", { id: "stray-open", class: "press", href: `${originOf(stray.app, here)}${stray.path}`, target: "_blank", rel: "noopener noreferrer" }, words.press)]
                  : [el("button", { id: "stray-again", class: "press", type: "button", "data-do": "stray-again", ...(words.busy ? { disabled: "" } : {}) }, words.press)]),
        );
    } else $("lead").replaceChildren();
    drawLauncher();
    drawStore();
    $("launcher-root").hidden = !launcherUp();
    $("store-screen").hidden = !who || !!stray || !storeUp;
    drawAddRow();
};
$<HTMLInputElement>("store-find").addEventListener("input", (event) => {
    sought = (event.target as HTMLInputElement).value;
    drawStore();
    // (The store is asked once the typing rests.)
    clearTimeout(listSoon);
    listSoon = setTimeout(readStore, 250);
});

// ---------------------------------------------------------------------
// THE WELCOME of a new account (desk.ts `Welcome`): an itinerary of the
// dock's own. Only the dock can go from one app to the next, so the dock
// holds the list: Profile, at its own welcome page (`/welcome.html`), and
// then the landing page. Each page asks its one question AS THE ACCOUNT,
// through its own plugin; the dock draws none of it and knows no answer.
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
// HOW IT IS ASKED FOR: the dock's address, `/?welcome` (desk.ts
// `welcomeAsked`; whatever made the new account sends it there). IT NAMES
// NOBODY: what an address says after `welcome` (an inviter, an invitation)
// is not read, no app is asked about it, and no page of the itinerary is
// handed a name.

/**
 * THE DOCK'S ADDRESS FOR A WELCOME PAGE IS THE APP'S ALONE (`/@profiles/`), never the page's own path. The itinerary
 * says which page it is: while a welcome stands at an app, that app's address shows its step (`show`).
 * (When this was written the node answered an address of the dock's that ends like a file, `/@profiles/welcome.html`,
 * with "not found", so such an address also broke on a reload. That is no longer so, for any app's place: the
 * dock's site lists `/@` as its routes, site-settings/_routes, gofractally/psibase#2740. The rule stays for the
 * itinerary's own sake: the step is the itinerary's to show, not an address's to name.)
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
    slots.delete(app);
    left.delete(app);
    closed(desk, app);
};

/** The frame of an app whose page did not come up (`silent`), or went elsewhere (`left`), is taken away, so that showing the app makes it anew. */
const tryAgain = (app: string) => {
    if (!silent.has(app) && !left.has(app)) return;
    const frame = frames.get(app);
    if (frame) {
        forget(frame);
        frame.remove();
        frames.delete(app);
    }
    greeted.delete(app);
    silent.delete(app);
    slots.delete(app);
    left.delete(app);
};

/** The itinerary is over (done, or left): nothing of it is kept, and no app stays at its welcome page. */
const endWelcome = () => {
    // (One that waits for the dock's own page, desk.ts `later`, is not ended by where the person goes meanwhile: `welcomeEnds`.)
    if (!welcomeEnds(desk)) return;
    for (const app of Object.keys(desk.routes)) if (app !== active) dropWelcomePage(app);
    save();
};

/** The step the itinerary stands at, of the apps this network has. */
const welcomeStep = () => (desk.welcome && !desk.welcome.later ? welcomeSteps(apps.map((a) => a.app))[desk.welcome.at] : undefined);

/** IT IS KNOWN WHETHER A WELCOME APPLIES (its step is in front by now, or there is none): the dock's own page may paint the landing page. */
const welcomeDecided = () => {
    if (welcomeKnown === "decided") return;
    welcomeKnown = "decided";
    drawDesktop();
    draw();
};

/** Shows the step the itinerary stands at; after the last, the landing page. */
const stepWelcome = () => {
    if (!who || !desk.welcome) return;
    // (One that waited for the dock's own page: this is that time.)
    if (desk.welcome.later) {
        delete desk.welcome.later;
        save();
    }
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
// thin line under the name (under the picture on a phone). WHILE THE
// PAGE'S OWN HOST IS NOT CONNECTED, "No network" stands under the name
// (host-link.ts `networkWords`); where only the picture is drawn, the
// button has its notice dot and the words as its short reason
// (`accountReason`).
//
// THE NETWORK'S PANEL: the open apps, each with its close (net-panel.ts), then Home and
// "Get more apps". THE ACCOUNT'S PANEL: who it is; its fuel, as ONE row (a link to the billing app's page where the
// dock lists that app); its balance of the system token and of no other; the other accounts of this device; the rows
// that make an account under an auth service and "Log in to another account"; Profile, Account & keys, Settings,
// Sign out.
//
// THE FIGURES (fuel, balance) are the account's own. The dock asks the app
// that owns each, through the one supervisor (the dock's hooks), and shows
// what that app's client plugin answers: no amount is worked out here
// except the one percentage (desk.ts `fuelPercent`).
//
// WHICH APP THE FUEL IS ASKED OF IS THE CHAIN'S WORD (billing.ts): no
// billing service is named here. Where the chain names none, nobody bills:
// no fuel is drawn and no app is asked for it.

/**
 * "GET RESOURCES" IN THE BILLING APP (the base's: packages/system/VirtualServer/ui, `components/get.tsx`; an app a
 * network puts in its place has the same page): the first section of its one page, named by the fragment (the app's
 * host has no routes: a path would answer 404). The dock's address is `/@<the app>/#get`; a page that is open already
 * is told the route and brings the section into view.
 */
const GET_RESOURCES = "/#get";
/**
 * The accounts service: where an account's own page is ("Account settings": `/<account>/<tab>` of its site). The dock
 * names it as it names the service it asks who an account's auth service is (roles-hooks.ts). WHETHER ITS PAGE MAY
 * BE SHOWN IS NOT DECIDED BY THIS NAME: it is in nobody's list, and the dock frames it only where the chain says the
 * producers speak for its account (arrive.ts `isNetworksOwn`), as for any of the network's own pages.
 */
const ACCOUNTS_APP = "accounts";
const accountSettingsPath = (account: string) => `/${account}/profile`;

/** The account's fuel, in whole percent of its capacity; "none": this network does not bill; undefined: not known (yet). */
let fuel: { percent: number } | "none" | undefined;
/** The account's fuel when full, in digits, as the billing app last said it (for the share a background transaction used: `drawBackground`). */
let fuelFull = "";
/** The account's balance of the system token, as the wallet's plugin writes it, with the token's own name ("40.0000 psi"). */
let money: string | undefined;
/**
 * THE ACCOUNT'S PUBLISHED KEYS, ONE AN APP (packages/user/KeyRoots/APP-KEYS-DESIGN.md): what others seal to for the
 * account in that app. An app's key is published with something the person does in the app; HERE THE PERSON SEES
 * THEM AND CAN REMOVE ONE, by a press of their own and nothing else (one transaction of the account's). `rows`:
 * as the supervisor's frame said when the panel was opened (undefined: not said, or no directory). `rowBusy`: the
 * app whose row is being removed; `rowSaid`: why a removal did not happen.
 */
let rows: KeyRow[] | undefined;
/** How long after the account is known the dock looks for a key that is not this device's. */
const KEY_NOTICE_AFTER_MS = 4000;
let rowBusy = "";
/** (The account's own row has no app's name: whether a row is being removed is said apart.) */
let rowBusyOn = false;
let rowSaid = "";
/** The last read of the rows got no answer or a refusal: the panel says so (the supervisor's frame may be one that does not know the request). */
let rowsUnread = false;
const UNREAD_KEYS = "Could not read your published keys.";
/**
 * THE NETWORK HAS NO KEY DIRECTORY, as the supervisor's frame said in answer to a read of the rows (its refusal
 * begins with this word: Supervisor host/publish-roots.ts `NO_DIRECTORY`). From then on, while this page lives, the
 * dock asks for no key rows and no changed keys, and its panel has nothing about keys.
 */
const NO_DIRECTORY = "no-directory";
let noDirectory = false;
/** `atStart`: the look for the notice once the dock has settled (answered from the frame's marks alone); else the panel's read, after which `then` runs unless the network has no directory. */
const readKeyRows = (atStart = false, then?: () => void) => {
    const as = who;
    if (!as || !carry || apart !== undefined || rowBusyOn || noDirectory) return;
    void carry.keyRows(as, undefined, false, atStart).then(
        (said) => {
            if (who !== as || rowBusyOn) return;
            // (The look at the start says rows only where a mark is: no rows there is not "the account has none".)
            if (atStart && said.length === 0) return;
            then?.();
            rows = said;
            rowsUnread = false;
            // (The top bar says it too: ./dock notice, `drawTop`.)
            drawTop();
            drawPanels();
        },
        // (Not said: the panel says so in a sentence. Why, for whoever looks at the console.)
        (why: unknown) => {
            console.debug(`dock: the account's published keys were not said: ${String((why as Error)?.message ?? why)}`);
            if (String((why as Error)?.message ?? why).startsWith(NO_DIRECTORY)) {
                // (No directory on this network: nothing of keys is shown or asked for again.)
                [noDirectory, rows, rowsUnread] = [true, undefined, false];
                if (who === as) drawPanels();
                return;
            }
            if (who !== as) return;
            then?.();
            if (atStart) return;
            rowsUnread = true;
            drawPanels();
        },
    );
};
/** THE PERSON'S PRESS on "Remove" of `app`'s row. `pressed`: the browser's word that a person made the press (`isTrusted`); anything else sends nothing. */
const removeKeyRow = (app: string, pressed: boolean) => {
    const as = who;
    if (pressed !== true || !as || !carry || apart !== undefined || rowBusyOn || !rows?.some((row) => row.app === app)) return;
    // (A removed app's press is "Publish again": the hold is lifted on this device, and nothing is sent.)
    const again = rows.some((row) => row.app === app && row.kind === 0);
    rowBusy = app;
    rowBusyOn = true;
    rowSaid = "";
    drawPanels();
    void carry
        .keyRows(as, app, true)
        .then(
            (said) => {
                if (who !== as) return;
                rows = said;
            },
            (e: unknown) => {
                if (who !== as) return;
                rowSaid = `${again ? "Not changed" : "Not removed"}: ${e instanceof Error ? e.message : String(e)}`.slice(0, 200);
            },
        )
        .finally(() => {
            if (who !== as) return;
            rowBusy = "";
            rowBusyOn = false;
            drawTop();
            drawPanels();
        });
};
/**
 * WHAT THE PERSON IS TOLD OF A ROW THAT HOLDS ANOTHER PASSKEY'S KEY (`app` "": the account's own row), in the dock's
 * own words: what it means here, what the press does, what it costs, and what it does to their other devices.
 * (The words are billing.ts `keyWords`: they name fuel as what pays only where the chain names an app that bills.)
 */
const otherSentence = (app: string): string => (app === ACCOUNT_ROW ? keyWords(billed.app).account : keyWords(billed.app).app(app));
/** What the person is told of THE ACCOUNT'S OLDER KEY ROOTS where another passkey's are published: what it means here, and that nothing here changes it. */
const OTHER_ROOTS =
    "The key roots published for your account were not made by the passkey on this device. They are what the network checks this account's signatures for stored files against, so what this device signs for them may be refused. They may come from another passkey of yours. Nothing was changed, and this device cannot replace them.";
/** THE DOCK'S NOTICE: the rows that hold another passkey's key, as they were last read (none: nothing is said). */
const otherRows = (): KeyRow[] => (who && rows ? rows.filter((row) => row.other) : []);
/**
 * OTHER PEOPLE'S KEYS THAT CHANGED since this device last wrote to them (the directory's plugin keeps what it used:
 * `key_of`). Until the person says so here, NOTHING IS SEALED TO THE NEW KEY OR THE OLD ONE: an app that asks for
 * the key is told it changed. The press is the person's own; not pressing is "do not use it".
 */
let changedKeys: ChangedKey[] = [];
/** The directory's word on them, watched since it was last asked for: the way to stop it. */
let changedWatch: (() => void) | undefined;
/** The last read of them was refused or not answered; and why the last press changed nothing. */
let changedUnread = false;
let changedSaid = "";
const UNREAD_CHANGED = "Could not read whether anybody's key has changed.";
let changedBusy = "";
const changedId = (key: ChangedKey) => `${key.account} ${key.app}`;
/** There are more changed keys than are listed; and the apps past what one app makes this device remember (`ChangedKeys` of the directory's plugin). */
let changedMore = false;
let fullApps: string[] = [];
const MORE_CHANGED = "And more: the rest are listed once some of these are settled.";
const fullSentence = (app: string) => `${app} has more contacts than this device remembers keys for; a changed key among them would not be shown.`;
const readChangedKeys = () => {
    const as = who;
    if (!as || !carry || apart !== undefined || changedBusy || noDirectory) return;
    changedWatch?.();
    changedWatch = hooks.changedKeys((now) => {
        // (Refused, or no answer: the panel says so in a sentence, since this list is the only place a changed key is shown.)
        if (now.error) {
            console.debug(`dock: the keys that changed were not said: ${now.error.reason}`);
            if (who !== as) return;
            changedUnread = true;
            return drawPanels();
        }
        if (!now.data || who !== as || changedBusy) return;
        changedKeys = now.data.keys;
        changedMore = now.data.more;
        fullApps = now.data.full;
        changedUnread = false;
        drawPanels();
    });
};
/** THE PERSON'S PRESS on "Use the new key" of one of them (`pressed`: the browser's word that a person made it). */
const adoptChangedKey = (id: string, pressed: boolean) => settleChangedKey(id, pressed, "adopt", "Not changed");
/**
 * THE PERSON'S PRESS on "Dismiss" of one that is the account's own answer (not what the chain holds): it is not
 * adopted and no longer listed; the key in use stays in use, and the same key said again is not listed again.
 */
const dismissChangedKey = (id: string, pressed: boolean) => settleChangedKey(id, pressed, "dismiss", "Not dismissed");
const settleChangedKey = (id: string, pressed: boolean, what: "adopt" | "dismiss", not: string) => {
    const as = who;
    const key = changedKeys.find((k) => changedId(k) === id);
    if (pressed !== true || !as || !carry || apart !== undefined || changedBusy || !key || (what === "dismiss" && !key.answer)) return;
    changedBusy = id;
    drawPanels();
    void (what === "adopt" ? hooks.adoptKey(key) : hooks.dismissKey(key))
        // (Refused with no words of the directory's: it is no longer the key that was shown, or nothing was held. The list is read again below.)
        .then((settled) => void (changedSaid = settled.state === "applied" ? "" : settled.refused === undefined ? `${not}: the key is no longer the one shown. Look again.` : `${not}: ${settled.refused}`.slice(0, 200)))
        .finally(() => {
            if (who !== as) return;
            changedBusy = "";
            // (Whatever was answered: what the directory says now is what is listed.)
            readChangedKeys();
            drawPanels();
        });
};
const changedKeysList = (): Node[] => {
    const said = [
        ...(changedUnread ? [el("div", { class: "item", id: "me-changed-keys-unread", role: "status" }, el("small", {}, UNREAD_CHANGED))] : []),
        ...(changedSaid ? [el("div", { class: "item", id: "me-changed-keys-said", role: "status" }, el("small", {}, changedSaid))] : []),
        // (An app past what it makes this device remember: said here, since for its later contacts nothing would be listed.)
        ...fullApps.map((app) => el("div", { class: "item", "data-full-app": app, role: "status" }, el("small", {}, fullSentence(app)))),
    ];
    if (!changedKeys.length) return said.length ? [el("div", { class: "head", id: "me-changed-keys" }, el("span", {}, "Keys that changed")), ...said] : [];
    return [
        el("div", { class: "head", id: "me-changed-keys" }, el("span", {}, "Keys that changed")),
        ...changedKeys.flatMap((key) => {
            const whose = key.app ? `${key.account}'s key in ${key.app}` : `${key.account}'s key`;
            const busy: Record<string, string> = changedBusy === changedId(key) ? { disabled: "" } : {};
            // (Only the account's own answer can be dismissed: a key the chain holds that changed stays until it is settled.)
            const dismiss = key.answer
                ? [
                      el(
                          "button",
                          { class: "item", type: "button", "data-dismiss-key": changedId(key), ...busy },
                          el("div", {}, `${whose} — Dismiss`, el("small", {}, `Keep the key this device uses for ${key.account} in ${key.app}, and do not show this one again.`)),
                      ),
                  ]
                : [];
            return [el(
                "button",
                { class: "item", type: "button", "data-changed-key": changedId(key), ...(changedBusy === changedId(key) ? { disabled: "" } : {}) },
                el(
                    "div",
                    {},
                    `${whose} has changed — Use the new key`,
                    el(
                        "small",
                        {},
                        `${whose} has changed since you last wrote to them. This happens when they start again with another passkey; it also happens when someone else controls their account. Until you choose, nothing is sent to them privately from this device. Before: ${key.was}. Now: ${key.now}. Press only if you are sure it is theirs (ask them, by another way, to read you the second line).`,
                    ),
                ),
            ), ...dismiss];
        }),
        ...(changedMore ? [el("div", { class: "item", id: "me-changed-keys-more", role: "status" }, el("small", {}, MORE_CHANGED))] : []),
        ...said,
    ];
};
/** The rows: a head, then an app a row with its "Remove". Nothing where the account has published no key. */
const keyRowsList = (): Node[] => {
    const unread = rowsUnread ? [el("div", { class: "item", id: "me-key-rows-unread", role: "status" }, el("small", {}, UNREAD_KEYS))] : [];
    if (!rows?.length) return unread.length ? [el("div", { class: "head", id: "me-key-rows" }, el("span", {}, "Published keys")), ...unread] : [];
    return [
        el("div", { class: "head", id: "me-key-rows" }, el("span", {}, "Published keys")),
        ...rows.map((row) =>
            rowBusyOn && row.app === rowBusy && row.kind !== KIND_ROOTS
                ? el("div", { class: "item", "data-key-row": row.app, "data-key-state": row.kind === 0 ? "releasing" : "removing" }, el("div", {}, row.app || "Your account's key", el("small", {}, row.kind === 0 ? "One moment…" : keyWords(billed.app).removing)))
                : row.other && row.kind === KIND_ROOTS
                  ? el("div", { class: "item", role: "status", "data-key-row": "", "data-key-state": "other-roots" }, el("div", {}, "Your account's key roots: not this device's", el("small", {}, OTHER_ROOTS)))
                : row.other
                  ? el(
                        "button",
                        { class: "item", type: "button", "data-key-row": row.app, "data-remove-key": row.app, "data-key-state": "other" },
                        el("div", {}, `${row.app || "Your account's key"}: not this device's key — Remove`, el("small", {}, otherSentence(row.app))),
                    )
                : row.kind === 0
                  ? el(
                        "button",
                        { class: "item", type: "button", "data-key-row": row.app, "data-remove-key": row.app, "data-key-state": "removed" },
                        el("div", {}, `${row.app}: Removed — Publish again`, el("small", {}, `You removed your key in ${row.app}, and ${row.app} is not let publish it again from this device. Press to allow it: the key then goes with the next thing you do in ${row.app}, and nothing is sent now. (Another device of yours may still publish it.)`)),
                    )
                  : el(
                      "button",
                      { class: "item", type: "button", "data-key-row": row.app, "data-remove-key": row.app, "data-key-state": "published" },
                      el("div", {}, row.app, el("small", {}, `Others seal messages to you in ${row.app} with this key. Press to remove it: until ${row.app} publishes it again, people who have not written to you there before reach you by your first-contact key.`)),
                  ),
        ),
        ...(rowSaid ? [el("div", { class: "item", id: "me-key-rows-said" }, el("small", {}, rowSaid))] : []),
        ...unread,
    ];
};
/** The system token: the one the network bills in, as the billing app says. 0: not known. */
let sysToken = 0;
/**
 * WHICH APP BILLS, AS THE CHAIN NAMES IT (billing.ts): asked through the dock's own host for the account signed in,
 * where it is not known. An app, or "nobody bills", once answered is this load's. A READ THAT FAILED IS NOT "NOBODY":
 * nothing of fuel is drawn, no app is asked for it, and the next thing that would have refreshed the figures asks the
 * chain again (`openFigures`). Nothing asks on a clock.
 */
const billed = billing(() => askBilling((input, init) => fetch(input, init))(who));
/** The app the fuel is asked of; "": the chain names none, or its word is not read. */
const fuelApp = () => billed.app ?? "";
/** What that app is called, as the dock calls an app (its account, where it knows no name for it). */
const fuelName = () => appOf(fuelApp())?.name || `@${fuelApp()}`;
/**
 * THE FUEL AND THE BALANCE ARE WATCHED (the dock's hooks: each a live query of its app's plugin, which answers again
 * whenever the figure changes). Nothing here asks a second time, and nothing runs on a clock. `…Watch`: the way to
 * stop each. `moneyToken`: the token the balance's is open for (the one the fuel names). `…Again`: where the last
 * thing a watch was handed is a failure, the way to open it again: taken when the person opens their panel, and when
 * they act as themselves again (`watchFigures`).
 * WHILE THERE IS NO ANSWER, OR THE ANSWER IS A FAILURE, NO FIGURE IS SHOWN: a figure that is not being followed is
 * not left standing.
 */
let fuelWatch: (() => void) | undefined;
let moneyWatch: (() => void) | undefined;
let moneyToken = 0;
let fuelAgain: (() => void) | undefined;
let moneyAgain: (() => void) | undefined;
/** Why the fuel, and the balance, could not be read, in the watch's own words; undefined: it was (or has not answered yet). THE FIGURE AS LAST SEEN STAYS beside it: which of the two a place shows is `placeShows`. */
let fuelCant: string | undefined;
let moneyCant: string | undefined;
/** Whether the page's host, and the host behind each of the dock's channels, is connected to the network, as that host says it (host-link.ts). */
const link = hostLink(DOCK_APP);
/** THE SHORT REASONS, each the answering app's own, as a person would say it. */
// (`apps`: the network could not be asked which apps it starts an account with. Who answers that is the chain itself, no app.)
const CANT = { money: "Can't reach the wallet", store: "Can't reach the App Store", apps: CANT_APPS } as const;
/** (The fuel's: the billing app by the name the dock calls it.) */
const cantFuel = () => `Can't reach ${fuelName()}`;
/** The reason and the one press, as a row in the value's own place. `which`: what its press opens again. */
const cantRow = (why: string, which: "fuel" | "money" | "store" | "apps", id?: string) =>
    el("button", { class: "item cant", type: "button", ...(id ? { id } : {}), "data-do": "again", "data-again": which }, el("span", { class: "dot notice", "aria-hidden": "true" }), el("span", { class: "why" }, why), el("span", { class: "again" }, "Try again"));
/** Whether the fuel could not be read of the app that bills, and its place says so (the host is connected; the app does not say that the network does not bill). */
const fuelIsCant = () => !!fuelApp() && fuel !== "none" && placeShows(fuelCant, link.dark(fuelApp())) === "cant";
/** The first of the account's menu rows that could not start, as its short reason; "": none, or the host is not connected (then nothing is marked: the words "No network" say so). */
const menuCant = (): string =>
    rolePath.length ? "" : fuelIsCant() ? cantFuel() : isListed(WALLET_APP) && placeShows(moneyCant, link.dark(WALLET_APP)) === "cant" ? CANT.money : "";
/** Whether the figures were shown for this account yet: from then on the chain's word on who bills is asked for again where it is not read (`onHostState`), the balance is opened as soon as the store names the wallet, and the fuel's row is drawn again when the store names its app (`noteCards`). */
let figuresShown = false;
/** Neither is watched any longer (a role is in use, or this device's supervisor is not the account's: nothing is asked then). */
const stopFigures = () => {
    fuelWatch?.();
    moneyWatch?.();
    fuelWatch = moneyWatch = fuelAgain = moneyAgain = undefined;
    fuelCant = moneyCant = undefined;
    moneyToken = 0;
};
/** Whether the account's own figures may be watched now. (IN A ROLE NOTHING IS: no bar is shown for a role, and the figures are the person's, not the role's.) */
const figuresMay = () => !!carry && !!who && apart === undefined && !rolePath.length;

/** The balance is watched, once the fuel has named the token it is in: opened where it is not open (or is open for another token). */
const openMoney = () => {
    const as = who;
    if (!figuresMay() || !sysToken || !isListed(WALLET_APP) || (moneyWatch && moneyToken === sysToken)) return;
    moneyWatch?.();
    moneyAgain = undefined;
    moneyToken = sysToken;
    moneyWatch = hooks.money(sysToken)((now) => {
        if (who !== as) return;
        moneyAgain = now.error?.retry;
        // Not read: the amount as last seen stays, and which of the two its place shows is `placeShows`. (Said where somebody looking can read it.)
        if (now.error) {
            console.debug(`dock: the balance of ${as} was not read: ${now.error.reason}`);
            moneyCant = now.error.reason;
        } else if (now.data === undefined) return;
        else {
            moneyCant = undefined;
            money = now.data ? `${now.data.amount} ${now.data.label}`.slice(0, 48) : undefined;
        }
        drawTop();
        drawPanels();
    });
};
/** Each of the two that is not watched is opened, where it may be; the bar is drawn with each answer as it comes. */
const openFigures = () => {
    const as = who;
    if (!figuresMay()) return;
    // WHICH APP BILLS IS NOT READ (not asked yet, or its read failed): the chain is asked, and with its answer the
    // figures are opened. A read that fails opens nothing and draws nothing; the next call here asks again.
    if (billed.app === undefined)
        return void billed.read().then((named) => {
            if (named === undefined || who !== as) return;
            openFigures();
            drawTop();
            drawPanels();
        });
    // (THE APP THE CHAIN NAMES is asked, listed in the store or not. It names none: nobody bills, and no app is asked.)
    const app = billed.app;
    if (!fuelWatch && app)
        fuelWatch = hooks.fuel(app)((now) => {
            if (who !== as) return;
            fuelAgain = now.error?.retry;
            // Not read: the figure as last seen stays, and which of the two its place shows is `placeShows`. (Said where somebody looking can read it.)
            if (now.error) {
                console.debug(`dock: the fuel of ${as} was not read: ${now.error.reason}`);
                fuelCant = now.error.reason;
            } else if (!now.data) return;
            else {
                fuelCant = undefined;
                if (!now.data.enabled) fuel = "none";
                else {
                    // (The account's own tank. `balance` and `capacity` are whole numbers of the billing token's smallest unit.)
                    const percent = fuelPercent(now.data.balance, now.data.capacity);
                    fuel = percent === undefined ? undefined : { percent };
                    fuelFull = now.data.capacity;
                    if (now.data.token) sysToken = now.data.token;
                }
            }
            drawTop();
            drawPanels();
            openMoney();
        });
    openMoney();
};
/**
 * THE FIGURES ARE SHOWN FROM NOW ON, AND WATCHED: when the dock has started as the account, when the person opens
 * their panel, and when they act as themselves again (a role was left, this device's supervisor is the account's
 * again). One that is not watched is opened; one that is being answered, or whose last answer was a failure, is left
 * as it is: a failure is opened again by the person's "Try again" in its place (`again`), or when the host says it is
 * connected again (`onHostState`). Never by a clock.
 */
const watchFigures = () => {
    figuresShown = true;
    if (!figuresMay()) stopFigures();
    else openFigures();
    drawTop();
    drawPanels();
};
/**
 * "Try again", in the place of a value that could not be read: its watch is opened again. THE APP STORE IS TRIED AS
 * ONE: its list and its featured apps are answered by the one plugin, so the press opens whichever of them failed,
 * and reads the categories where they are not read.
 */
const again = (which: string | undefined) => {
    if (which === "fuel") fuelAgain?.();
    else if (which === "money") moneyAgain?.();
    else if (which === "store") storeAgain();
    // (The network's starting grid: asked of the chain again.)
    else if (which === "apps") askStart();
};
const storeAgain = () => {
    for (const open of [listAgain, featuredAgain]) open?.();
    readCategories();
};
/**
 * A HOST SAID ITS STATE, on the dock's channel to `app`'s plugin (carry.ts `hostState`). Where whether it is connected
 * to the network changed, everything that shows it is drawn: the page's own host, and "No network" stands on the bar
 * or is gone from it (host-link.ts `networkWords`); every value stays as last seen. AN APP'S HOST IS CONNECTED AGAIN: what that app answers and failed
 * meanwhile is opened again, now and by this word of the host's alone, and the failure is not kept (the answer, or
 * the next failure, says what its place shows).
 */
const onHostState = (app: string, status: string, session: number | undefined) => {
    const changed = link.said(app, status, session);
    if (!changed) return;
    if (changed === "back") {
        // (The page's own host: the Roles section is read again, as it is when the account's panel is opened.)
        if (app === DOCK_APP) readRoles();
        // (And the network's starting grid is asked for again, where it could not be asked: through that same host.)
        if (app === DOCK_APP) askStart();
        // (And which app bills, where the chain's word on it is not read: through that same host. `openFigures`)
        if (app === DOCK_APP && figuresShown && billed.app === undefined) openFigures();
        if (app === fuelApp() && fuelAgain) {
            fuelCant = undefined;
            fuelAgain();
        }
        if (app === WALLET_APP && moneyAgain) {
            moneyCant = undefined;
            moneyAgain();
        }
        if (app === STORE_APP) {
            if (listAgain) storeCant = undefined;
            storeAgain();
        }
    }
    drawTop();
    drawPanels();
    drawDesktop();
    // ("Add to Home" in the dock's line over the store's page is offered, or no longer: the page's own host.)
    drawCarried();
};

const hereNow = () => `${location.pathname}${location.search}${location.hash}`;

// THE PRIVATE PART OF A LINK STAYS IN THIS TAB (kept-fragment.ts). Every place the dock gives to a page it sends the
// tab to (sign-in, sign-up, a switch, "Account & keys") is `placeForRound()`: this address WITHOUT its fragment, the
// fragment kept in this tab for the way back. Back at the same place, it is put on the address again, before
// anything reads the address.
// (`tabKeeper`: this tab's store AS THE BROWSER GIVES IT, for the two records of a place that are not filed by
// network, each for the reason said where it is kept: the fragment's, kept-fragment.ts, and the visitor's round,
// arrive.ts `visitorRound`. Everything else of this tab goes through `kept.tab`.)
/* eslint-disable no-restricted-properties -- the one place this source names the tab's store: the two records above are not filed by network */
const tabKeeper = (): Storage | undefined => {
    try {
        return window.sessionStorage;
    } catch {
        return undefined;
    }
};
/* eslint-enable no-restricted-properties */
const placeForRound = () => roundPlace(tabKeeper(), hereNow(), Date.now());
{
    const back = location.hash.length < 2 ? takeFragment(tabKeeper(), `${location.pathname}${location.search}`, Date.now()) : "";
    if (back) history.replaceState(history.state, "", `${location.pathname}${location.search}${back}`);
}
const networkLabel = () => brand.name ?? networkName ?? NETWORK;
// (The network's profile was read, or is another: the bar, the landing page and what pwa.ts says are drawn again.)
brand.onChange(() => {
    drawDesktop();
    draw();
});

/**
 * The fuel as a line: under the account's name, under its picture, and across its section of the panel. While the
 * page's host says it is not connected the line stays as last seen (the sign of that is the words "No network":
 * host-link.ts `networkWords`). Connected, a fuel that could not be read has no line (its reason is in the account's
 * panel, and the notice dot on the button).
 */
const fuelLine = () => {
    if (!fuel || fuel === "none" || fuelIsCant()) return undefined;
    const filled = el("i");
    filled.style.width = `${fuel.percent}%`;
    return el("span", { class: `fuel${fuel.percent < 10 ? " low" : ""}`, title: `Fuel: ${fuel.percent}%` }, filled);
};
const only = <T>(...nodes: (T | undefined | false)[]) => nodes.filter((n): n is T => !!n);

const fillTop = () => {
    const net = networkLabel();
    const netButton = $("net");
    // (The network's own logo where it has one; else a letter, as for an app with no picture.)
    const logo = brand.logo ? el("img", { class: "mark net icon", id: "net-logo", alt: "", "aria-hidden": "true", src: brand.logo }) : mark(`network ${NETWORK}`, net, "mark net");
    netButton.replaceChildren(logo, el("b", {}, net), el("span", { class: "caret", "aria-hidden": "true" }, "▾"));
    // (Nobody signed in: it opens no list of an account's apps; a press goes to the dock's own first page.)
    netButton.setAttribute("aria-label", who ? `${net}: your apps` : `${net}: the first page`);
    if (who) {
        netButton.setAttribute("aria-haspopup", "true");
        netButton.setAttribute("aria-expanded", String(panel === "net"));
    } else {
        netButton.removeAttribute("aria-haspopup");
        netButton.removeAttribute("aria-expanded");
    }
    (netButton as HTMLButtonElement).disabled = !who && !active;

    // WHICH APP IS OPEN: the dock's own word (its list's name for the app in front), and nothing the app said.
    const known = active ? appOf(active) : undefined;
    $("here").replaceChildren(
        ...(active
            ? [mark(active, known?.name ?? active), el("b", {}, known?.name ?? active)]
            : settingsPage.up
              ? [el("span", { class: "mark plain", "aria-hidden": "true" }, "⚙"), el("b", {}, "Settings")]
              : who && storeUp && !stray
                ? // (The store's list, the screen behind its icon: the dock's own name for the store.)
                  [mark(STORE_APP, appOf(STORE_APP)?.name ?? STORE_APP), el("b", {}, appOf(STORE_APP)?.name ?? STORE_APP)]
                : [el("span", { class: "mark plain", "aria-hidden": "true" }, "⌂"), el("b", {}, "Home")]),
    );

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

    const me = $<HTMLButtonElement>("me");
    me.setAttribute("aria-expanded", String(panel === "me"));
    // NOBODY IS SIGNED IN: this place is THE CALL TO SIGN IN, and not a menu (arrive.ts `accountControl`).
    const call = accountControl(knownWho(answered, who));
    // (Not known yet who is there: no call and no menu, and no press is taken.)
    me.disabled = call.is === "wait";
    if (call.is !== "menu" || !who) {
        me.dataset.notice = "";
        me.dataset.call = "1";
        const label = call.is === "call" ? call.label : "";
        me.replaceChildren(el("b", {}, label));
        me.setAttribute("aria-label", label);
        me.removeAttribute("aria-expanded");
        me.removeAttribute("aria-haspopup");
        me.title = "";
        return;
    }
    delete me.dataset.call;
    me.setAttribute("aria-haspopup", "true");
    // IN A ROLE THE BUTTON SAYS SO, ALWAYS (roles-core.ts `barOf`): the path, each crumb a step back, and the level's
    // chip; on a narrow bar the deepest name, the depth and the chip (dock.css). Only what the dock knows is here:
    // the person, the accounts entered, the level.
    // (NO ROLE IS DRAWN BEFORE THE NETWORK HAS ANSWERED WHO IS SIGNED IN, nor while it cannot be reached: `stackFor`.)
    const role = barOf(who, stackFor(knownWho(answered, who), rolePath));
    document.body.dataset.role = role ? "1" : "";
    me.classList.toggle("path", !!role);
    if (role) {
        me.dataset.notice = "";
        me.dataset.level = role.level;
        me.setAttribute("aria-label", role.label);
        me.title = pathWords(who, rolePath);
        me.replaceChildren(
            el(
                "span",
                { class: "crumbs" },
                ...role.crumbs.flatMap((c, i) => [
                    ...(i ? [el("span", { class: "sep", "aria-hidden": "true" }, "›")] : []),
                    "gap" in c
                        ? el("span", { class: "crumb gap" }, "…")
                        : el("span", { class: `crumb${c.last ? " last" : ""}`, ...(c.last ? {} : { "data-crumb": c.account, title: c.person ? `Return to @${c.account}` : `Back to ${c.label}` }) }, mark(c.account, c.label, c.person ? "avatar" : "mark role"), el("span", {}, c.label)),
                ]),
            ),
            el("span", { class: "deep" }, mark(inUse(who, rolePath), role.deepest, "mark role"), el("b", {}, role.deepest), el("i", {}, `·${role.depth}`)),
            el("span", { class: `lvl ${role.level}`, id: "role-level" }, role.chip),
            el("span", { class: "caret", "aria-hidden": "true" }, "▾"),
        );
        return;
    }
    delete me.dataset.level;
    // THE NOTICE: a published key of the account's is not this device's. The dock's own word (the supervisor's frame
    // said it); it leads to the account's panel, where the row says what it means and has its Remove.
    const wrong = otherRows();
    const notice = wrong.length ? `A published key is not this device's: ${wrong.map((row) => row.app || (row.kind === KIND_ROOTS ? "your account's key roots" : "your account's")).join(", ")}. Open to see.` : "";
    me.dataset.notice = notice ? "keys" : "";
    // NO NETWORK IS SAID IN WORDS, and only while the page's own host is not connected (host-link.ts): under the
    // account's name, where the name is drawn; where only the picture is, the same dot and the words as the
    // button's short reason, after the notice of the keys where there is one. The panel it opens says them first.
    const off = networkWords(link.down);
    // (A ROW OF THE PANEL THIS BUTTON OPENS COULD NOT START: the same dot, and the row's short reason as the button's,
    // where no key is noticed. While the host is not connected no row says so: `menuCant`.)
    const said = accountReason(notice || menuCant(), link.down);
    me.setAttribute("aria-label", `Your account: ${who}${fuelLine() && fuel && fuel !== "none" ? `, fuel ${fuel.percent}%` : ""}${said ? `. ${said}` : ""}`);
    me.title = said || `Signed in as ${who}`;
    me.replaceChildren(
        ...(said ? [el("span", { class: "dot notice", "aria-hidden": "true" })] : []),
        mark(who, who, "avatar"),
        el("span", { class: "who" }, acct(who), ...(off ? [el("small", { class: "off", id: "me-off" }, off)] : []), ...only(fuelLine())),
        el("span", { class: "ava" }, mark(who, who, "avatar"), ...only(fuelLine())),
        el("span", { class: "caret", "aria-hidden": "true" }, "▾"),
    );
};
/**
 * THE BAR IS NOT DRAWN AGAIN UNDER A PRESS THAT IS ON ITS WAY in it (what its buttons show is put anew at each draw:
 * the network's mark, the account's, its fuel): once the press is over (press-hold.ts).
 */
const topHold = pressHold($("top"), window, fillTop);
const drawTop = () => topHold.draw();

type Panel = "net" | "me" | "intro";
/** What the bar has open. */
let panel: Panel | undefined;
let forgot = false;

const openPanel = (which: Panel) => {
    // (No account: no panel of an account's things, whoever asks.)
    if (!who) return;
    const moved = panel !== which;
    panel = which;
    forgot = false;
    document.body.dataset.panel = which;
    drawTop();
    drawPanels();
    // (A row that makes an account whose service the chain has not answered about yet is asked about. `waysAsked`.)
    if (which === "me") void waysAsked.run();
    // (The account's figures are watched: one that is not watched is opened by this press.)
    if (which === "me") watchFigures();
    // (And the roles of the account in use, with what waits in each.)
    if (which === "me") readRoles();
    // (And its published keys: asked when the panel is opened, never at the dock's start.)
    // (The changed keys are the same directory's: asked once the rows' answer shows there is one.)
    if (which === "me") readKeyRows(false, readChangedKeys);
    // The keyboard goes where the eye went.
    if (moved) window.setTimeout(() => $(`panel-${which}`).querySelector<HTMLElement>("button, a")?.focus({ preventScroll: true }), 30);
};

const closePanel = () => {
    if (!panel) return;
    const was = panel;
    const within = $(`panel-${was}`).contains(document.activeElement);
    panel = undefined;
    delete document.body.dataset.panel;
    drawTop();
    drawPanels();
    if (within) $(was).focus({ preventScroll: true });
};

/**
 * THE NETWORK'S PANEL (net-panel.ts draws it): THE OPEN APPS, the one most recently in front first, each with its
 * close; then Home and "Get more apps". With no app open the list is not there.
 */
const netPanel = (): (Node | string)[] => {
    return netPanelOf(el, mark, {
        narrow: document.body.dataset.width === "narrow",
        // (In a tab of a browser, on a narrow window: "Improve your experience", the first row. And "Update", only while a new build of the dock is ready. pwa.ts.)
        first: pwa.rows("net"),
        open: opens.list().map((app) => ({ app, name: appOf(app)?.name ?? app, about: appOf(app)?.about ?? "" })),
        front: active,
    });
};

/**
 * THE PERSON CLOSES AN APP (the × of its row in the network's panel): its frame is taken away, with what was on top
 * of the stage for it, and nothing is kept of where it was; the app in front closed, the home screen is shown. The
 * panel stays, and the keyboard, where the press was a key's, stays in the list.
 */
const closeApp = (app: string, byKey: boolean) => {
    const closes = () => [...$("panel-net").querySelectorAll<HTMLElement>(`[${NET_CLOSE}]`)];
    const at = closes().findIndex((one) => one.getAttribute(NET_CLOSE) === app);
    if (!opens.close(app) || !byKey) return;
    const now = closes();
    (now[Math.min(Math.max(at, 0), now.length - 1)] ?? $("panel-net").querySelector<HTMLElement>("button, a"))?.focus({ preventScroll: true });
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
/** The settings whose file is being read now (a reading of settings that are no longer in use holds no other back). */
let syncing: Settings<HomeSettings> | undefined;
let syncedAt = 0;
/**
 * The settings whose first reading ended since the dock started as the account, by where each is kept on this device
 * (`settingsStoreFor`): their list of apps is known when they are in use again, after a role. AND FOR EACH, WHETHER
 * THIS DEVICE HAS SEEN WHAT ITS FILE HOLDS, by its last reading (grid.ts `fileSeen`): `mayAddRemove` goes by it.
 */
const settingsRead = new Map<string, boolean>();
/** The vault's and the file's calls of the settings in use, watched for that (grid.ts `watchedFile`). Undefined: they have no file. */
let settingsWatch: ReturnType<typeof watchedFile> | undefined;
/** Where the settings in use are kept on this device (`settingsStoreFor`): which account in use this is ("": nobody). */
let settingsKey = "";
/**
 * WHETHER "Add" AND "Remove" ARE OFFERED NOW (grid.ts `mayChange`): the page's own host is connected (the press is
 * a write of the account's settings through the dock's own plugin: `link.down`, and no other app's host), the list
 * is known, and where the press would write the account's first list, only where this device has seen what the
 * account's file holds. Where they are not, nothing is shown in their place.
 */
const mayAddRemove = (): boolean => !!settings && mayChange({ down: link.down, state: list.state(), own: settings.get().apps !== undefined, remote: settings.remote, fileRead: settingsRead.get(settingsKey) === true });
/**
 * THE SAME, WITH WHY NOT where not (add-field.ts `mayAdd`: "yes" exactly where `mayAddRemove` holds, by the same five
 * facts): for the two places that draw a press as not offered and say the reason: the row "Add an app", and "Remove
 * from Home" on the dock's note over an app that cannot open inside this page.
 */
const mayNow = (): May => (settings ? mayAdd({ down: link.down, state: list.state(), own: settings.get().apps !== undefined, remote: settings.remote, fileRead: settingsRead.get(settingsKey) === true }) : "loading");
/**
 * "Remove from Home" on the dock's note over `app`, whose page did not come up in its frame (`why`: desk.ts
 * `whyNotShown`): whether the press is there, and why it is not offered now (arrive.ts `mutedRemove`). The one rule
 * for drawing the press and for taking it.
 */
const noteRemove = (app: string, why: "no-referer" | "refused") => mutedRemove({ why, listed: inDock(app), store: app === STORE_APP, cant: whyNot(mayNow())?.line });
/**
 * "Add to Home" in the dock's line over the store's page of `app`: whether the press is there (only for an app the
 * store lists), and why it is not offered now (arrive.ts `carriedAdd`; add-field.ts `cantAdd`: what this device does
 * not know, then a home screen that is full). The one rule for drawing the press and for taking it.
 */
const lineAdd = (app: string) => carriedAdd({ app, name: storeKnown.get(app)?.name ?? "", listed: storeKnown.has(app), cant: cantAdd(mayNow(), list.names().length >= MAX_APPS) });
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
 * vault may have been opened meanwhile; another device may have written), and when other settings are in use (a
 * role entered or left: `takeSettings`). NEVER STOPS OR SAYS ANYTHING: a locked vault, no file, no folder, no fuel:
 * the device's copy stands and the next call tries again.
 * THE FIRST READING FOR THE SETTINGS IN USE IS WHAT THE ACCOUNT'S LIST OF APPS WAITS FOR: when it ends, whatever it
 * found, the list is known and an app's page may be framed (grid.ts `loaded`).
 */
const syncSettings = () => {
    const mine = settings;
    if (!mine || syncing === mine || !carry || apart !== undefined || device === undefined) return;
    syncing = mine;
    const first = syncedAt === 0;
    const key = who ? settingsStoreFor(who, rolePath) : "";
    syncedAt = Date.now();
    // (What this reading asks of the store and of the vault is noted from here: grid.ts `watchedFile`.)
    const watch = settingsWatch;
    watch?.begin();
    const loading = mine.load();
    // WHETHER THIS DEVICE HAS SEEN WHAT THE FILE HOLDS, by this reading (grid.ts `fileSeen`). Noted first: whoever is
    // told that the reading ended goes by it. ("Add" and "Remove" are offered, or no longer: the home screen and
    // the store's rows say so, and "Add to Home" in the dock's line over the store's page.)
    const noteRead = (ended: FileReading["ended"]) => {
        if (settings !== mine) return;
        const offered = mayAddRemove();
        settingsRead.set(key, !!watch && fileSeen(watch.ended(ended)));
        if (mayAddRemove() !== offered) {
            drawDesktop();
            drawCarried();
        }
    };
    void loading.then(
        (done) => noteRead(done ? "read" : "not"),
        () => noteRead("failed"),
    );
    const read = loading.catch(() => false);
    if (first) list.loaded(read);
    void read.then((done) => {
        if (syncing === mine) syncing = undefined;
        if (settings !== mine) return;
        const now = done && !mine.unwritten;
        if (now !== synced) {
            synced = now;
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
    // (A question about a host was for the account that is gone: it goes with it, held or not.)
    if (questionStep(hostWanted, { account: true }) === "go") dropHost();
    // ("Add an app": what was typed, asked or said there was for the account before. add-field.ts `clear`.)
    addRow.clear();
    settings = undefined;
    if (!who) {
        // (Nobody: no settings, and no list of apps.)
        settingsKey = "";
        list.clear();
        takeList();
        return void keepPreferences(null);
    }
    const as = who;
    // (THE DESK IN USE is this account's own too, apart from the person's and from every other role's: what is open
    // and where. settings-core.ts `deskFor`.)
    desk = deskFor(stored, who, rolePath);
    // KEPT PER PERSON, PER ROLE ACCOUNT IN USE (roles-core.ts `settingsSlot`): what the person sets in a role holds
    // only while they act as that account; their own are untouched. IN A ROLE THEY ARE ON THIS DEVICE ONLY for now:
    // the file (the person's `roles/<role>/apps/home/...`, sealed for that role) is the Files app's and the vault's
    // to give, and neither does yet; so no file is read or written and nothing is sealed.
    const inRole = rolePath.length > 0;
    const key = settingsStoreFor(who, rolePath);
    settingsKey = key;
    // (This device's copy, bound here to where these settings are kept and to no other place afterwards: a change
    // kept after a role was entered or left lands in the copy it was made for. settings-core.ts `settingsCopy`.)
    // (THE COPY OF THIS NETWORK, and of no other: a copy kept for the same name on another chain is another
    // account's, and the settings' first load would WRITE it into this account's file where it has none yet.)
    const copy = settingsCopy(kept.local, who, rolePath);
    /** A change could not be put in the account's file now: the panel says the settings are on this device (till a later try succeeds). */
    const notWritten = () => {
        if (settings !== mine || !synced) return;
        synced = false;
        drawPanels();
    };
    /** A write of the file got through, and the store has not kept the device's copy since. */
    let wroteFile = false;
    let made: Settings<HomeSettings> | undefined = undefined;
    // (The vault's calls and the file's are handed to the settings WATCHED, grid.ts `watchedFile`: what a reading of
    // the file asked of them says whether this device has seen what the file holds, `syncSettings`.)
    const watch = watchedFile();
    settingsWatch = inRole ? undefined : watch;
    const mine = (settings = openSettings<HomeSettings>({
        account: who,
        app: DOCK_APP,
        name: "preferences",
        defaults: HOME_SETTINGS,
        clean: cleanSettings,
        cache: {
            read: copy.read,
            write: (text) => {
                copy.write(text);
                // (THE DEVICE'S COPY IS KEPT AFTER A WRITE OF THE FILE GOT THROUGH, with what is still unwritten then said
                // in it: that is when the panel's word of where the settings are kept is right again. Not a moment
                // after the write was asked for: the store marks it written later than that, by more in one engine
                // than in another.)
                if (!wroteFile || !made || settings !== made) return;
                wroteFile = false;
                if (synced === !made.unwritten) return;
                synced = !made.unwritten;
                drawPanels();
            },
        },
        // THE VAULT'S TWO CALLS, through the one supervisor on the dock's own channel (carry.ts `seal`): the app is the
        // supervisor's word (the dock's origin), the account is this one, and no key comes here.
        seal: inRole ? undefined : watch.sealing({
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
        }),
        // THE FILE, `@<account>/apps/home/preferences` of the account's own files: the dock's client plugin asks the
        // Files app's for it (Home client-plugin; the dock's hooks). A write is one transaction from the account's fuel;
        // nobody is asked.
        store: inRole ? undefined : watch.filing({
            read: async () => {
                carrying();
                return asked(hooks.settingsFile);
            },
            write: async (bytes) => {
                try {
                    carrying();
                    const wrote = await hooks.writeSettings(bytes);
                    if (wrote.state !== "applied") throw new Error(wrote.refused ?? "not written");
                } catch (e) {
                    // NOT WRITTEN (the folder was ended in Files, no fuel, the node is away): the device's copy holds
                    // the change, the panel says where the settings are kept now, and nobody is asked anything.
                    notWritten();
                    throw e;
                }
                // (Written: the store keeps the device's copy next, `cache.write` above.)
                wroteFile = true;
            },
        }),
    }));
    made = mine;
    synced = false;
    syncedAt = 0;
    // THE LIST OF APPS IS THESE SETTINGS' (grid.ts). Known at once where they have no file (a role's), where their
    // file was read since the dock started as the account, and, a role entered or left, where this device has the
    // list (`knownAtOnce`); else it is this device's copy until the file is read (`syncSettings`, below), and no app
    // is framed meanwhile. Drawn as it is now by whoever called.
    list.clear(knownAtOnce({ remote: mine.remote, readBefore: settingsRead.has(key), switched: appsRead, has: mine.get().apps !== undefined }));
    takeList();
    // (The file said otherwise than this device had: taken as a choice made here is.)
    mine.subscribe((now) => {
        if (settings !== mine || who !== as) return;
        keepPreferences(as, { appearance: now.appearance });
        tellPreferences();
        // (What the file keeps for an app that is not in the account's list goes as at a reading of the list.)
        dropAppSettings();
        // (Which apps may reach the account while closed may have come from its file.)
        peer.sync();
        draw();
        drawDesktop();
        // (And which apps are the account's: an app added or removed, here or as the file said. `listSaid`)
        list.said();
        // (The file holds no list of the account's own after all: the network's starting grid is asked for.)
        askStart();
    });
    dropped.read();
    // (And what these settings keep for an app that is not in the list, where the list is known: a role's are opened with it read.)
    dropAppSettings();
    const now = mine.get();
    keepPreferences(who, { appearance: now.appearance });
    // THE FILE OF THESE SETTINGS IS READ NOW, where the supervisor's frame is this account's already (a role entered
    // or left); else when it says so (`onDevice`). It is the person's own file whatever role is in use (the dock's
    // own plugin is always told the person: Supervisor host/acting.ts `toldAs`); a role's settings have none.
    syncSettings();
    // AND THE NETWORK'S STARTING GRID IS ASKED OF THE CHAIN, beside that reading and not after it, where these
    // settings hold no list of the account's own on this device (`askStart`: once answered it is the network's, and
    // is not asked for again while this page lasts).
    askStart();
};

/**
 * THE APP THAT WAS PUT DOWN FOR AN ACCOUNT IN USE when it was last left (a role entered or left, and the list then
 * put in use lacked the app that was in front): by where that account's settings are kept on this device, in this
 * page's memory. It is in front again, with no press, when that account is in use again (grid.ts `frontAfter`).
 */
const putDown = new Map<string, string>();
/** The app in front and where it is, with whether it is one of the apps of the list in use: asked BEFORE other settings are put in use. */
type Front = { app: string; at: string | undefined; listed: boolean };
const frontOf = (app: string | undefined, at: string | undefined): Front | undefined => (app ? { app, at, listed: inDock(app) } : undefined);
/**
 * OTHER SETTINGS ARE PUT IN USE FOR A ROLE ENTERED OR LEFT (`takeSettings`: the settings, their list of apps, the
 * desk), and what is in front then is worked out (grid.ts `frontAfter`). Returns the app to show again once the
 * frame knows the stack (`showAgain`). Where the app that was in front is not one the account now in use has, the
 * home screen is shown at once, at the dock's own address.
 */
const switchSettings = (was: Front | undefined): { app: string; at: string | undefined } | undefined => {
    const from = settingsKey;
    takeSettings();
    // (The same settings are in use as before: nothing was entered or left.)
    if (settingsKey === from) return was;
    const next = frontAfter(was, { has: inDock, left: putDown.get(settingsKey), place: (app) => desk.routes[app] });
    putDown.delete(settingsKey);
    if (next.put) {
        putDown.set(from, next.put);
        showDesktop(true);
    }
    return next.front;
};
/** The app worked out there is shown: at its address, which is put in the tab's history where the tab is not at that app already. */
const showAgain = (front: { app: string; at: string | undefined }) => show(front.app, front.at, parse(location.pathname, location.search, location.hash)?.app !== front.app);

/** The person chose how things look. */
const choose = (appearance: Appearance) => {
    if (!who || !settings) return;
    putSettings({ appearance });
    keepPreferences(who, { appearance });
    tellPreferences();
    drawPanels();
    // (The choice that holds keeps the keyboard: the panel was drawn anew.)
    document.querySelector<HTMLElement>(`#settings [data-do="look-${appearance}"]`)?.focus();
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

// ---------------------------------------------------------------------
// ROLES (roles-core.ts has the rules, roles-hooks.ts the answers). The account's panel lists the accounts the
// account in use may adopt; entering one makes it the account in use: EVERY OPEN SLOT IS LOADED ANEW and told the
// role account and the level, never the person; the bar says the role for as long as it lasts.

/**
 * The Roles section is read: the roles of the account in use, and what waits in each. NOT WHILE THE PAGE'S HOST SAYS
 * IT IS NOT CONNECTED: nothing could answer, and the section stays as last seen (`rolesSection`); it is read when the
 * host says it is connected again (`onHostState`).
 */
const readRoles = () => {
    if (who && !link.down) void roleRows.read(inUse(who, rolePath));
};
/**
 * The Roles section as last read: the roles of the account in use, each with what waits; or THAT IT COULD NOT BE READ,
 * which is never drawn as "none" (roles-core.ts `rolesAsked`, `rolesDrawn`).
 */
const roleRows = rolesAsked<Role>(
    // (Asked again where the host's session ended under it: a role was just entered or left. roles-core.ts `readThrough`.)
    (of) =>
        readThrough(
            () => roles.rolesOf(of),
            () => !!who && inUse(who, rolePath) === of,
        ),
    () => {
        // (A frame made before the list was known takes the first one that is: enter-ask.ts.)
        const listed = listedNow();
        if (who && listed) loadNotes.known(inUse(who, rolePath), listed);
        drawPanels();
    },
);
/** The accounts the registry lists for the account in use, as last read; undefined: not known (not read, or it failed). */
function listedNow(): string[] | undefined {
    if (!who) return undefined;
    const drawn = rolesDrawn(roleRows.known(inUse(who, rolePath)));
    return drawn.draw === "rows" ? drawn.rows.map((r) => r.account) : drawn.draw === "none" ? [] : undefined;
}
/**
 * THE ACCOUNT IN USE CHANGED (a role entered or left): nothing of the account before stays loaded, the settings are
 * the new account's (kept per person, per role), and the app in front is loaded anew as it.
 */
// Where Home keeps the stack of the account across a reload of its own page (roles-core.ts `ROLE_KEY`): THIS TAB'S
// session storage at Home's own origin, by network (no app's frame is of this origin; another tab has its own stack;
// it ends with the browser session). What is read back is only a claim: the supervisor's frame asks each account's
// own auth service the person's level NOW, and until it has, nothing an app sends goes out (the frame signs nothing
// for a page the dock says is in a role).
/** The person signs out: the role they were in is not kept for the next one who logs in as them in this tab. */
const forgetKeptRole = () => {
    try {
        if (who) kept.tab.removeItem(ROLE_KEY(who));
    } catch {
        // No such storage: nothing was kept.
    }
};
const keepRole = () => {
    if (!who) return;
    try {
        if (rolePath.length) kept.tab.setItem(ROLE_KEY(who), JSON.stringify(rolePath));
        else kept.tab.removeItem(ROLE_KEY(who));
    } catch {
        /* storage refused: the stack lasts as long as the page */
    }
};
/**
 * The services that are a rung's own on the stack in use (the person's included), AS THE SUPERVISOR'S FRAME READ THEM
 * FROM THE CHAIN when it confirmed the stack (`sayRole`): they act for the person. `roleConfirmed`: the frame has
 * answered for the stack as it is now; until then nothing an app sends goes out.
 */
let roleAuth: string[] = [];
let roleConfirmed = false;
/** Pages waiting to be told who is signed in until the stack is confirmed (`shownTo`). */
const roleWaiters: (() => void)[] = [];
/** The auth services the dock listens to for a change of members (`hearMembers`), each with the way to stop. */
const membersHeard = new Map<string, () => void>();
/**
 * THE MEMBERS OF AN ACCOUNT CHANGED, says the client plugin of an auth service on the stack in use (the contract's
 * event; heard, never polled): the dock's channel to each such service is opened and listened on.
 */
const hearMembers = () => {
    if (!carry || !rolePath.length) return;
    for (const service of roleAuth) {
        // (Opened again each time: the dock's channel to the service is, where it was closed meanwhile.)
        membersHeard.get(service)?.();
        // (Read at the event's block or after: roles-core.ts `eventBlockOf`.)
        membersHeard.set(
            service,
            hooks.members(service)((now) => void (now.data && roleAuth.includes(service) && reconfirm(now.data.block))),
        );
    }
};
/**
 * THE STACK IN USE COULD NOT BE READ (roles-core.ts `confirmDown`, `unread`): how many askings in a row that is, the
 * timer of the next one, and whether the dock's notice of it is up. The stack stays shown; nothing an app sends goes
 * out (`roleConfirmed` is false: `sendHold`, `sendAfterConfirm`); it is asked again, each time after a longer wait
 * (reach.ts `nextWait`); once it has lasted the dock says so (`cantConfirmWords`), and the notice goes when it is read.
 */
let roleUnread = 0;
let roleRetry: number | undefined;
let roleUnreadSaid = false;
const roleRead = () => {
    roleUnread = 0;
    window.clearTimeout(roleRetry);
    if (roleUnreadSaid) roleNoteIs("closed");
    roleUnreadSaid = false;
};
const confirmedRole = () => {
    roleRead();
    roleConfirmed = true;
    // (THE STACK IS CONFIRMED: what waited for it is decided, before the pages that waited are shown. `settle`.)
    settle();
    // (And an `open` that a page of the stack's posted meanwhile is posted now, where its page is still there and the dock speaks for it: carry.ts `confirmed`.)
    carry?.confirmed();
    // (The person acts as themselves again, and the frame has said so: their figures are watched again. `roleChanged`)
    if (!rolePath.length) watchFigures();
    hearMembers();
    for (const go of roleWaiters.splice(0)) go();
};
/**
 * A ROLE WAS LEFT WITHOUT THE PERSON ASKING (the frame did not confirm it), and the notice of it is not acknowledged
 * yet (`leftRole`): its name, and the app that was in front. UNTIL OK NOTHING GOES OUT AS THE PERSON: no app is
 * framed, no page is told who is signed in, and what a plugin sends is held (roles-core.ts `sendHold`).
 */
let roleLeft: { name: string; front?: string; at?: string; listed?: boolean } | null = null;
const leftRole = (name: string) => {
    // (The app in front; or the one an address asked for that still waits for the account's list, `pending`.)
    // (`listed`: it was in front as one of the apps of the list in use now. The person's own list decides, when their
    // settings are put in use, whether it comes up: `switchSettings`. What an address asked for is shown through
    // `show`, which decides as for any address.)
    const front = active ?? pending?.app;
    roleLeft = { name, ...(roleLeft?.front ? { front: roleLeft.front, at: roleLeft.at, listed: roleLeft.listed } : front ? { front, at: active ? desk.routes[front] : pending?.path, listed: !!active && inDock(front) } : {}) };
    // (Whatever was typed for the role goes with its frames; the app in front is loaded afresh, as the person, on OK.)
    unloadAll();
    active = undefined;
    // (An address that waited for the stack's confirmation is the app that comes up on OK: `show` notes it. A page
    // that waited to be told who is signed in is gone with its frame, and waits on.)
    for (const go of roleWaiters.splice(0)) go();
    document.getElementById("role-left")?.remove();
    const ok = el("button", { class: "press", type: "button", "data-do": "role-left-ok", id: "role-left-ok" }, "OK");
    document.body.append(el("div", { id: "role-left", role: "alertdialog", "aria-modal": "true", "aria-labelledby": "role-left-words" }, el("div", { class: "card" }, el("p", { id: "role-left-words" }, roleLeftWords(name, who ? roles.nameOf(who) : "")), ok)));
    ok.focus();
};
/** OK: the notice is acknowledged. The person is themselves from here, and the app that was in front is loaded afresh. */
const leftRoleSeen = () => {
    const left = roleLeft;
    document.getElementById("role-left")?.remove();
    if (!left) return;
    roleLeft = null;
    console.debug(`dock: the notice of the role that was left is acknowledged; in front: ${left.front ?? "nothing"}`);
    for (const go of roleWaiters.splice(0)) go();
    // (The person's own settings, where they are not in use already, and the app that comes up by them.)
    const front = switchSettings(frontLeft(left));
    // (The person acts as themselves again: their figures are watched again. `roleChanged`)
    watchFigures();
    draw();
    drawDesktop();
    if (front && who) showAgain(front);
};
/** The app the notice holds for OK, as `switchSettings` takes it. */
const frontLeft = (left: NonNullable<typeof roleLeft>): Front | undefined => (left.front ? { app: left.front, at: left.at, listed: !!left.listed } : undefined);
/**
 * OTHER SETTINGS ARE PUT IN USE WHILE THE NOTICE IS UP (the stack the frame did not confirm was told to it by a role
 * entered, or was kept from before the page was loaded): the app that comes up on OK is worked out by them
 * (`switchSettings`), and `show` decides about it then as about any app asked for.
 */
const switchLeft = () => {
    if (!roleLeft) return;
    const was = frontLeft(roleLeft);
    const next = switchSettings(was);
    if (next !== was) roleLeft = { name: roleLeft.name, ...(next ? { front: next.app, at: next.at, listed: false } : {}) };
};
/**
 * WHO THE PAGE OF `app` IS TOLD IS SIGNED IN (roles-core.ts `shownAccount`): answered when the stack in use is
 * confirmed, never with a guess (a rung's own auth service is told another account than an ordinary app is).
 */
/** Runs `go` when the stack in use is confirmed: now, where it is (or none is in use). */
const whenRoleKnown = (go: () => void): void => (!roleLeft && (!who || !rolePath.length || roleConfirmed) ? go() : void roleWaiters.push(() => whenRoleKnown(go)));
/** What the dock's hello tells the page of `app` of who is signed in: the account `shownTo` says, with the level where that is the account in use. */
const pageSession = (app: string): { account: string | null; level?: string } => {
    const told = shownAccount(who, rolePath.map((step) => step.account), roleConfirmed, roleAuth, app) ?? null;
    const said = appSession(who, rolePath);
    return told === said.account ? said : { account: told };
};
const shownTo = (app: string): string | null | Promise<string | null> => {
    const told = roleLeft ? undefined : shownAccount(who, rolePath.map((step) => step.account), roleConfirmed, roleAuth, app);
    return told !== undefined ? told : new Promise<void>((go) => roleWaiters.push(go)).then(() => shownTo(app));
};
/**
 * THE SUPERVISOR'S FRAME IS TOLD THE ROLE IN USE (roles-hooks.ts `tellRole`). It reads each rung's auth service from
 * the chain and asks each the level now; a stack it does not confirm is LEFT, with everything, and Home says so in
 * words. Resolves when it is told.
 */
const sayRole = async (atLeast?: number): Promise<void> => {
    const as = who;
    roleConfirmed = false;
    // (This asking takes the place of one that waited to be made again.)
    window.clearTimeout(roleRetry);
    if (!as || !carry) return;
    const stack = rolePath.map((step) => step.account);
    const same = () => who === as && rolePath.map((step) => step.account).join() === stack.join();
    // (The empty stack: the frame is told nobody's role is in use.)
    if (!stack.length) {
        await tellRole([]).catch(() => undefined);
        if (!same()) return;
        roleAuth = [];
        return confirmedRole();
    }
    // THE RUNGS THAT CONFIRM ARE KEPT (roles-core.ts `confirmDown`): asked whole, then without the last rung, …
    const down = await confirmDown(stack, (rungs) => tellRole(rungs, atLeast));
    if (!same()) return;
    if (down.unread) {
        // IT COULD NOT BE READ: nothing is concluded. The stack is kept as it is and shown; nothing is sent; asked again.
        console.debug(`dock: the role could not be confirmed just now: ${down.why ?? ""}`);
        roleUnread++;
        if (saysUnread(roleUnread) && !roleUnreadSaid) {
            roleUnreadSaid = true;
            roleNote("unread", cantConfirmWords(roles.nameOf(stack[stack.length - 1])));
        }
        roleRetry = window.setTimeout(() => void (same() && !roleConfirmed && !roleLeft && confirmNow(atLeast)), nextWait(roleUnread - 1));
        return;
    }
    roleRead();
    if (down.kept === stack.length && down.said) {
        roleAuth = down.said;
        return confirmedRole();
    }
    if (down.kept > 0 && down.said) {
        // A RUNG COULD NOT BE ENTERED: the person stays in the role they entered it from, and is told in plain words.
        console.debug(`dock: ${stack[down.kept]} was not confirmed through ${stack[down.kept - 1]}: ${down.why ?? ""}`);
        roleSaid = notEnteredWords(roles.nameOf(stack[down.kept]), roles.nameOf(stack[down.kept - 1]));
        rolePath = rolePath.slice(0, down.kept);
        roleAuth = down.said;
        keepRole();
        roleNote("not-entered", roleSaid);
        return confirmedRole();
    }
    const told = down.why ?? "";
    console.debug(`dock: the role was not confirmed: ${told}`);
    // SAID IN WORDS, never carried on silently as the person.
    // AND ACKNOWLEDGED before anything goes out as the person (`leftRole`): the person may believe they still act
    // as the role. The frame is told nobody's role is in use; the pages and sends wait for the OK.
    roleSaid = `You are no longer acting as ${roles.nameOf(stack[stack.length - 1])}.`;
    rolePath = [];
    roleAuth = [];
    keepRole();
    leftRole(roles.nameOf(stack[stack.length - 1]));
    await tellRole([]).catch(() => undefined);
};
/**
 * THE STACK IN USE IS CONFIRMED AGAIN BY THE FRAME (members changed, or a send is about to go out). The rungs that
 * still confirm are kept; where one is gone the apps are loaded afresh as the account now in use; where none
 * confirms the role is left with the blocking notice (`sayRole`). Resolves when the frame has answered.
 */
let reconfirming: Promise<void> | undefined;
const reconfirm = (atLeast?: number): Promise<void> => {
    // (A confirmation that is under way may have read before the event that now asks: this one follows it.)
    if (reconfirming && atLeast !== undefined) return reconfirming.then(() => reconfirm(atLeast));
    // (The stack waits to be asked again because it could not be read, and an event now asks: asked at once, at the event's block.)
    if (who && rolePath.length && !roleConfirmed && roleUnread > 0 && atLeast !== undefined && !reconfirming) return confirmNow(atLeast);
    if (!who || !rolePath.length || !roleConfirmed) return reconfirming ?? Promise.resolve();
    return confirmNow(atLeast);
};
/** The asking itself (`reconfirm`; and the asking again of a stack that could not be read, `sayRole`). */
const confirmNow = (atLeast?: number): Promise<void> => {
    const as = who;
    if (!as) return Promise.resolve();
    const before = rolePath;
    const front = active;
    const at = front ? desk.routes[front] : undefined;
    const done = sayRole(atLeast).then(() => {
        if (reconfirming === done) reconfirming = undefined;
        if (who !== as || rolePath === before || roleLeft) return;
        // (A rung is gone: no app goes on as the account that was in use.)
        unloadAll();
        // (Whether it was in front as one of that account's apps: asked while its list is still the one in use.)
        const was = frontOf(front, at);
        active = undefined;
        roleRows.forget();
        sessionAuth.forget();
        void readSessionAuth();
        // (The settings of the account now in use, with its own list and desk: the app in front by them.)
        const again = switchSettings(was);
        draw();
        drawDesktop();
        readRoles();
        if (again) showAgain(again);
    });
    return (reconfirming = done);
};
const roleChanged = () => {
    // (In a role the person's figures are not asked for, `watchFigures`: they are watched again once the person acts as
    // themselves and the frame has said so, `confirmedRole`, `leftRoleSeen`.)
    if (rolePath.length) stopFigures();
    // (The dock's small notice was of the role as it was.)
    roleNoteIs("role-changed");
    // (And what could not be read was the stack before: the count and the asking again are that stack's.)
    roleUnread = 0;
    roleUnreadSaid = false;
    window.clearTimeout(roleRetry);
    // (The app in front, and whether it is one of the apps of the account in use until now: asked while its list
    // and its desk are still the ones in use.)
    const was = frontOf(active, active ? desk.routes[active] : undefined);
    const as = who;
    const before = rolePath;
    keepRole();
    unloadAll();
    roleRows.forget();
    // (The auth service that may be framed was the account before's.)
    sessionAuth.forget();
    void readSessionAuth();
    // THE SETTINGS OF THE ACCOUNT NOW IN USE, with its own list of apps and its own desk; nothing of the account
    // before's is changed by it. THE APP IN FRONT stays in front where the account now in use has it too (or it is
    // not an app of a list: the store, "Account & keys"); where it has not, the home screen is shown, and the app is
    // in front again when the account it was put down for is in use again (`switchSettings`).
    let again = switchSettings(was);
    closePanel();
    draw();
    drawDesktop();
    readRoles();
    // (The app in front is shown again when the frame knows the role: its plugin starts as the account it is told.)
    void sayRole().then(() => {
        if (who !== as) return;
        // (A role that was left unasked, and its notice holds no app: the one that was to come up here, as it is by
        // the settings still in use. It comes up when the notice is acknowledged, `leftRoleSeen`.)
        if (roleLeft && !roleLeft.front && again) roleLeft = { ...roleLeft, front: again.app, at: again.at, listed: inDock(again.app) };
        if (rolePath !== before) {
            // (The stack the frame confirmed is another: a rung could not be entered, or the role was left unasked.
            // Other settings again, and the app in front by them.)
            if (roleLeft) switchLeft();
            else {
                again = switchSettings(again && frontOf(again.app, again.at));
                // (What the person opened meanwhile was by the list of the stack that was not confirmed: nothing of
                // an app the account now in use has not stays loaded.)
                if (listRead()) dropGone();
            }
            draw();
            drawDesktop();
            readRoles();
        }
        if (roleLeft) return;
        // (Its page went with the frames, and it is still the app noted as in front: loaded afresh, as the account
        // now in use. Not where the person opened something else meanwhile, which then is the app in front.)
        if (again && (!active || (active === again.app && !frames.has(again.app)))) showAgain(again);
    });
};
/** One role deeper: only one the registry lists for the account in use, at the level it gives NOW. */
const enterRole = (account: string) => {
    const as = who;
    if (!as) return;
    const of = inUse(as, rolePath);
    const drawn = rolesDrawn(roleRows.known(of));
    if (drawn.draw !== "rows" || !drawn.rows.some((r) => r.account === account)) return;
    // (The registry's level is the lowest along the way to it; asked again NOW, so that a row drawn a while ago
    // does not enter a role the person has since lost.)
    void roles.rolesOf(of).then((now) => {
        if (who !== as || inUse(as, rolePath) !== of) return;
        enterListed(as, of, account, now);
    });
};
/** THE STEP INTO A ROLE, from the registry's answer of NOW for the account in use: the menu's row, and a page's ask. */
const enterListed = (as: string, of: string, account: string, now: readonly Role[]) => {
    // (By number: a page asks by the account's name, and the registry may say an account as the text of its number.)
    const fresh = listedRow(now, account);
    if (!fresh) return readRoles();
    // (An owned account is marked owned from the row's own word, `via` or none: roles-core.ts `enteredFrom`.)
    const next = entered(as, rolePath, enteredFrom(fresh, of, roles.nameOf(account)));
    if (next.length === rolePath.length) return;
    rolePath = [...next];
    roleSaid = "";
    roleChanged();
};
/**
 * A PAGE ASKS THE DOCK TO GO ON AS AN ACCOUNT IT JUST MADE (enter-ask.ts has the rule and its four conditions). What
 * is not honoured is ignored: a line on the console, and nothing said to the page.
 */
const enterAskedBy = (page: Shown & { id: PageId }, said: { account?: unknown }) => {
    const ignored = (why: string) => console.warn(`home: ${page.app} asked to go on as an account and was not heard: ${why}`);
    const heard = enterHeard({
        frame: { inFront: page.app === active, approval: !!page.asked, left: left.has(page.app) },
        // (Read the moment the message arrives: the browser's word of a press lasts a moment.)
        pressed: pressedNow(navigator),
        account: said.account,
    });
    if (typeof heard === "string") return ignored(heard);
    const as = who;
    if (!as) return ignored("nobody-signed-in");
    const of = inUse(as, rolePath);
    const listedAtLoad = loadNotes.of(page.id, of);
    void Promise.all([roles.rolesOf(of), roles.authServiceOf(heard.account)]).then(
        ([now, authService]) => {
            // (The account in use changed meanwhile, or the frame is gone: it was asked of what is no longer there.)
            if (who !== as || inUse(as, rolePath) !== of || pages.get(page.id)?.frame !== page.frame) return ignored("it-changed-meanwhile");
            const step = enterAsked({ app: page.app, account: heard.account, authService, listed: now.map((r) => r.account), listedAtLoad });
            if (step !== "enter") return ignored(step);
            enterListed(as, of, heard.account, now);
        },
        () => ignored("it-could-not-be-read"),
    );
};
/** Back to a point on the path: the person (every role is left), or a role entered. */
const returnRole = (account: string) => {
    if (!who) return;
    const next = returnedTo(who, rolePath, account);
    if (next.length === rolePath.length) return;
    rolePath = [...next];
    roleChanged();
};
// AN ACCOUNT'S MEMBERS CHANGED (the account service's event; heard, never polled): if that took the person out of a
// role they are in, the role is left AT ONCE, with everything under it, and the panel says why.
roles.onMembersChanged((change) => {
    if (!who || !rolePath.length) return;
    const next = afterRemoval(who, rolePath, change);
    if (next.length === rolePath.length) return;
    roleSaid = `You no longer have a role in ${roles.nameOf(change.account)}.`;
    rolePath = [...next];
    roleChanged();
});

const rolesSection = (): Node[] => {
    if (!who) return [];
    const of = inUse(who, rolePath);
    const drawn = rolesDrawn(roleRows.known(of), rolePath.length ? roles.nameOf(of) : undefined);
    const head = el("div", { class: "head" }, el("span", {}, rolePath.length ? `Roles of ${roles.nameOf(of)}` : "Roles"));
    const rule = el("div", { class: "rule" });
    // (Not answered yet: the section keeps its place, and says neither "none" nor that it failed. Nor does a read
    // that failed as the network went say so while the host is not connected: no network has one sign, the words
    // "No network" (host-link.ts `networkWords`).)
    if (drawn.draw === "waiting" || (drawn.draw === "failed" && link.down)) return [head, el("p", { class: "said", id: "roles-waiting" }, "\u00a0"), rule];
    if (drawn.draw === "none") return [head, el("p", { class: "said", id: "roles-none" }, drawn.words), rule];
    if (drawn.draw === "failed") return [head, el("p", { class: "said", id: "roles-failed", role: "status" }, drawn.words), el("button", { class: "item", type: "button", id: "roles-again", "data-do": drawn.again.press }, drawn.again.label), rule];
    const listed = rowsListed(drawn.rows, roles.nameOf);
    return [
        head,
        // (The registry's rows first, as it gave them; the owned accounts after, by name. roles-core.ts `rowsListed`)
        ...listed.rows.map((r) => {
            const name = roles.nameOf(r.account);
            const words = roleRowWords({ ...r, name }, r.via ? roles.nameOf(r.via) : "", r.waiting, r.ready);
            return el(
                "button",
                { class: "item role-row", type: "button", "data-role-enter": r.account, "aria-label": roleRowLabel(words) },
                mark(r.account, name, "mark role"),
                el("div", {}, el("span", { class: "name" }, words.name), el("small", {}, words.small)),
                ...(words.waits ? [el("span", { class: "waits" }, words.waits)] : []),
                // (An owned account has no level's chip: whose it is is the line under its name.)
                ...(words.level ? [el("span", { class: `lvl ${r.level}` }, words.level)] : []),
                ...(r.deeper || r.owned ? [el("span", { class: "chev", "aria-hidden": "true" }, "›")] : []),
            );
        }),
        // (THE REGISTRY'S ANSWER WAS CUT OFF: said, in a plain line under the rows.)
        ...(listed.more ? [el("p", { class: "said", id: "roles-more" }, MORE_WORDS)] : []),
        el("div", { class: "rule" }),
    ];
};
/** The account's panel IN A ROLE: the way back first, where the person is, who is charged, that account's own roles. */
const roleMenu = (person: string): (Node | string)[] => {
    const here = inUse(person, rolePath);
    const level = levelOf(rolePath);
    return [
        el("button", { class: "item ret-row", type: "button", id: "role-return", "data-role-return": person }, `← Return to @${person}`),
        ...(rolePath.length > 1 ? [el("button", { class: "item", type: "button", id: "role-back", "data-role-return": rolePath[rolePath.length - 2].account }, `← Back to ${rolePath[rolePath.length - 2].name}`)] : []),
        el("div", { class: "rule" }),
        el("div", { class: "item", id: "me-who" }, mark(here, roles.nameOf(here), "mark role big"), el("div", {}, el("b", {}, roles.nameOf(here)), el("small", { id: "role-path" }, `${[person, ...rolePath.map((step) => step.name)].join(" › ")} · ${level === "none" ? "" : LEVEL_NAME[level]}`))),
        el("p", { class: "said bill", id: "role-billed" }, billedWords(person, roles.nameOf(here))),
        el("div", { class: "rule" }),
        ...rolesSection(),
        el("button", { class: "item", type: "button", id: "me-account", "data-do": "account-settings" }, "Account settings"),
        el("button", { class: "item", type: "button", id: "me-security", "data-do": "role-page" }, "Sign-in & security"),
        el("button", { class: "item", type: "button", "data-do": "me-settings" }, "Settings"),
        el("button", { class: "item", type: "button", "data-do": "sign-out" }, "Sign out"),
    ];
};
/** Settings IN A ROLE: the person's own in that role, on this device; a one-time copy from their own. (The frame's one page in a role.) */
const roleSettings = (person: string): (Node | string)[] => {
    const name = roles.nameOf(inUse(person, rolePath));
    return [
        appearanceRow(),
        el("div", { class: "rule" }),
        el("button", { class: "item", type: "button", id: "role-copy", "data-do": "role-copy" }, el("div", {}, roleCopied ? "Copied" : `Copy settings from @${person}`, el("small", {}, "Copied once; later changes on either side do not follow"))),
        el("p", { class: "said", id: "me-kept" }, `Kept on this device, for you in ${name} only. Other members of ${name} cannot see or change them.`),
    ];
};
let roleCopied = false;
/** "Copy settings from @person": what the person has set as themselves on this device, into the role's, ONCE. */
const copyToRole = () => {
    if (!who || !rolePath.length || !settings) return;
    let own: Partial<HomeSettings> = {};
    try {
        const asPerson = JSON.parse(kept.local.getItem(settingsKeyOf(who)) ?? "null") as { values?: Record<string, unknown> } | null;
        own = cleanSettings(asPerson?.values ?? {});
    } catch {
        // Nothing kept as the person on this device: nothing to copy.
    }
    putSettings({ ...HOME_SETTINGS, ...own });
    const appearance = settings.get().appearance;
    keepPreferences(who, { appearance });
    tellPreferences();
    roleCopied = true;
    drawPanels();
};

/**
 * THE FUEL SECTION OF THE ACCOUNT'S PANEL: ONE ROW, drawn wherever the chain names an app that bills, listed in the
 * store or not. No section where the chain names none or its word is not read, or where that app says that the
 * network does not bill. It could not be read of that app, and the host is connected: its reason and the one press, in
 * the row's own place. THE ROW IS A LINK TO THAT APP'S PAGE ONLY WHERE THE DOCK LISTS THE APP (`isListed`: it opens
 * no other account's page); where it does not, the same row with the same figure, and nothing to press.
 */
const fuelRows = (): Node[] => {
    const app = fuelApp();
    if (!app || fuel === "none") return [];
    if (fuelIsCant()) return [cantRow(cantFuel(), "fuel", "me-fuel")];
    const figure = el("span", {}, "Fuel ", el("span", { class: "dim", id: "fuel-percent" }, fuel ? `${fuel.percent}%` : ""));
    return isListed(app)
        ? [el("button", { class: "item fuel-row", type: "button", id: "me-fuel", "data-open": app, "data-path": GET_RESOURCES, title: `Opens ${fuelName()}` }, el("div", { class: "line" }, figure, el("span", { class: "dim" }, "Get resources ›")), ...only(fuelLine()))]
        : [el("div", { class: "item fuel-row", id: "me-fuel" }, el("div", { class: "line" }, figure), ...only(fuelLine()))];
};
/**
 * THE SYSTEM TOKEN, and no other: the amount and the token's own name, as the wallet says them.
 * (THE ROW STANDS FROM THE PANEL'S FIRST PICTURE, its amount filled in when it is read: a row that appeared
 * a moment after the panel opened moved every row under it down by one, under the pointer.)
 */
const moneyRows = (): Node[] =>
    !isListed(WALLET_APP)
        ? []
        : placeShows(moneyCant, link.dark(WALLET_APP)) === "cant"
          ? [cantRow(CANT.money, "money", "me-money")]
          : [el("button", { class: "item", type: "button", id: "me-money", "data-open": WALLET_APP }, el("span", { class: "name" }, money ?? "\u00a0"), el("span", { class: "grow" }), el("span", { class: "dim" }, "Wallet ›"))];

const mePanel = (): (Node | string)[] => {
    if (!who) return [];
    if (rolePath.length) return roleMenu(who);
    const rest = account.accounts.filter((name) => name !== who);
    // (NO NETWORK: the words the bar's button led to, as the panel's first line, while the page's own host is not connected.)
    const off = networkWords(link.down);
    // (The account's figures, and the rule under them where there is one of them.)
    const figures = [...fuelRows(), ...moneyRows()];
    return [
        ...(off ? [el("p", { class: "said", id: "panel-off", role: "status" }, off)] : []),
        el("div", { class: "item", id: "me-who" }, mark(who, who, "avatar big"), el("div", {}, el("b", {}, acct(who)), el("small", {}, "Signed in, for every app here"))),
        el("div", { class: "rule" }),
        ...figures,
        ...(figures.length ? [el("div", { class: "rule" })] : []),
        ...(rest.length ? [el("div", { class: "head" }, el("span", {}, "Switch account"))] : []),
        ...rest.map((name) => el("button", { class: "item", type: "button", "data-switch": name }, mark(name, name, "avatar"), acct(name))),
        // MAKING a new account under an auth service, and LOGGING IN to an account that exists. The words and the
        // order are desk.ts `accountWays`.
        // (An auth service's own page that makes an account, in the stage: `make-account`, below. A ROW OF THOSE IS
        // DRAWN ONLY WHERE THE DOCK WOULD FRAME ITS PAGE, `mayShow`: account-ways.ts, where the rows are drawn; the
        // chain is asked for them when the dock starts and when this panel is opened, `waysAsked`.)
        ...accountWayRows(el, { make: makeAccountWays(), framed: mayShow }),
        el("div", { class: "rule" }),
        // THE ROLES: the accounts this one may adopt (none, and "could not be read", are each said: `rolesSection`). And why a role was left, once.
        ...(roleSaid ? [el("p", { class: "said", id: "role-said" }, roleSaid)] : []),
        ...rolesSection(),
        ...(isListed(PROFILE_APP) ? [el("button", { class: "item", type: "button", "data-open": PROFILE_APP }, "Profile")] : []),
        // ("Account settings": the page of the account in use at the accounts service, in the stage as any app's page is.)
        el("button", { class: "item", type: "button", id: "me-account", "data-do": "account-settings" }, "Account settings"),
        // (The account's own page at its account service, wherever that service says it lives: roles-hooks.ts `page`.)
        el("button", { class: "item", type: "button", id: "me-security", "data-do": "role-page" }, "Sign-in & security"),
        el("button", { class: "item", type: "button", "data-do": "manage" }, "Account & keys"),
        // (Its published keys are a section of Settings. A key of somebody else's that changed is said here: it waits for an answer.)
        ...changedKeysList(),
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

/** "MAY REACH ME WHEN CLOSED", for each app that could: those the account decided and those whose page asked to be present (no app is on by default). */
const reachRows = (): Node[] => {
    const now = settingsNow();
    const named = [...new Set([...REACH_DEFAULT, ...Object.keys(now?.reach ?? {}), ...peer.seen()])].filter(inDock).sort();
    if (!named.length) return [];
    return [
        el("div", { class: "rule" }),
        el("div", { class: "head" }, el("span", {}, "May reach you when closed")),
        ...named.map((app) => {
            const on = mayReachClosed(now, app);
            return el("button", { class: "item switch-row", type: "button", role: "switch", "aria-checked": String(on), "data-do": "reach", "data-app": app }, mark(app, appOf(app)?.name ?? app), el("div", {}, appOf(app)?.name ?? app, el("small", {}, on ? "People can reach you here while it is closed" : "Only while you have it open")), el("span", { class: `switch${on ? " on" : ""}`, "aria-hidden": "true" }));
        }),
    ];
};

/**
 * "MAY USE THE CAMERA AND MICROPHONE", for each app that could: those the account decided and those whose page asked
 * to be present at the introducer (an app that reaches people is the kind that calls). No app is on by default.
 */
const mediaRows = (): Node[] => {
    const now = settingsNow();
    const named = [...new Set([...MEDIA_DEFAULT, ...Object.keys(now?.media ?? {}), ...peer.seen()])].filter(inDock).sort();
    if (!named.length) return [];
    return [
        el("div", { class: "rule" }),
        el("div", { class: "head" }, el("span", {}, "May use the camera and microphone")),
        ...named.map((app) => {
            const on = mayUseMedia(now, app);
            return el("button", { class: "item switch-row", type: "button", role: "switch", "aria-checked": String(on), "data-do": "media", "data-app": app }, mark(app, appOf(app)?.name ?? app), el("div", {}, appOf(app)?.name ?? app, el("small", {}, on ? "For calls. Your browser still asks you first" : "Not allowed. Holds from the next time it is opened")), el("span", { class: `switch${on ? " on" : ""}`, "aria-hidden": "true" }));
        }),
    ];
};

/**
 * "BLOCKED FROM ASKING FOR APPROVALS": each app the account blocked from the dock's bar, and the press that lets it
 * ask again. (The dock's settings move to a frame of their own on claude/ui-track; this row goes with the others.)
 */
const askRows = (): Node[] => {
    const now = { asks: asksNow() };
    const named = Object.keys(now.asks ?? {}).filter((app) => !mayAsk(now, app) && inDock(app)).sort();
    if (!named.length) return [];
    return [
        el("div", { class: "rule" }),
        el("div", { class: "head" }, el("span", {}, "Blocked from asking for approvals")),
        ...named.map((app) => {
            const words = blockWords({ app, name: appOf(app)?.name ?? "" });
            return el("button", { class: "item ask-row", type: "button", "data-do": "asks-allow", "data-app": app, "aria-label": `${namedApp(app, appOf(app)?.name ?? "")}: ${words.row}. ${words.allow}` }, mark(app, appOf(app)?.name ?? app), el("div", {}, namedApp(app, appOf(app)?.name ?? ""), el("small", {}, words.row)), el("span", { class: "grow" }), el("span", { class: "act" }, words.allow));
        }),
    ];
};

/**
 * THE SUPERVISOR'S LIST, AS SETTINGS SHOWS IT: the lines of each of the account's apps, read from the supervisor when
 * Settings draws the section, after a line is taken back, and anew once the supervisor's records were erased (the
 * rules: hosts-core.ts `linesKept`). The dock keeps no list of its own: this is what was last read, for drawing, and
 * is nothing an app is answered from.
 */
const hostLinesKept = linesKept({
    who: () => who,
    apps: () => apps.map((a) => a.app),
    list: (asked) => {
        const door = carry;
        if (!door) return undefined;
        return Promise.all(asked.map((app) => door.outside(app, "outside-list").then((answer) => (answer.ok ? linesOf(answer.lines, app) : [])))).then((all) => all.flat());
    },
    changed: () => drawPanels(),
});

/**
 * "MAY CONTACT THESE HOSTS": each line of the supervisor's list for the account's apps, with the way to take it back;
 * and each (app, domain) the person refused ("asked and not allowed"), with the way to be asked again. Nothing while
 * there is none.
 */
const hostRows = (): Node[] => {
    const sorted = (of: Record<string, string[]> | undefined) => Object.entries(of ?? {}).sort(([a], [b]) => a.localeCompare(b));
    const refused = sorted(settings?.get().hostsRefused);
    const rows = (of: [string, string[]][], todo: string, label: (name: string, domain: string) => string, small: (name: string) => string, press: string) =>
        of.flatMap(([app, domains]) =>
            domains.map((domain) => {
                const name = appOf(app)?.name ?? app;
                return el("button", { class: "item switch-row", type: "button", "data-do": todo, "data-app": app, "data-domain": domain, "aria-label": label(name, domain) }, mark(app, name), el("div", {}, domain, el("small", {}, small(name))), el("span", { class: "dim" }, press));
            }),
        );
    const lines = hostLinesKept.shown();
    return [
        ...(lines.length
            ? [
                  el("div", { class: "rule" }),
                  el("div", { class: "head" }, el("span", {}, "May contact these hosts")),
                  ...lines.map((line) => {
                      const name = appOf(line.app)?.name ?? line.app;
                      // (A line the dock did not write, of another plugin or not a host of files, is shown as it is, and can be taken back like any.)
                      const shown = domainOf(line.host) ?? line.host;
                      const through = line.via === line.app ? "" : ` through ${appOf(line.via)?.name ?? line.via}`;
                      return el(
                          "button",
                          { class: "item switch-row", type: "button", "data-do": "host-remove", "data-app": line.app, "data-via": line.via, "data-host": line.host, "aria-label": `Stop ${name} contacting ${shown}` },
                          mark(line.app, name),
                          el("div", {}, shown, el("small", {}, domainOf(line.host) ? `${name} keeps files there${through}. They stay there if you remove this` : `${name} may contact it${through}`)),
                          el("span", { class: "dim" }, "Remove"),
                      );
                  }),
              ]
            : []),
        ...(refused.length
            ? [
                  el("div", { class: "rule" }),
                  el("div", { class: "head" }, el("span", {}, "Asked and not allowed")),
                  ...rows(refused, "host-forget", (name, domain) => `Let ${name} ask about ${domain} again`, (name) => `You said no. ${name} is not heard on it until you remove this`, "Remove"),
              ]
            : []),
    ];
};

const PANELS = ["net", "me", "intro"] as const;
/** What an open panel says, drawn into it: only when that changed. */
const fillPanel = (which: (typeof PANELS)[number]) => {
    const section = $(`panel-${which}`);
    // (Drawn while it is open; what it held stays while it goes away.)
    if (panel !== which || !who) return;
    const kids = which === "net" ? netPanel() : which === "me" ? mePanel() : introPanel();
    const holder = el("div", {}, ...kids);
    if (section.dataset.html === holder.innerHTML) return;
    const focused = section.contains(document.activeElement) ? (document.activeElement as HTMLElement) : undefined;
    const key = focused ? ["data-open", "data-do", NET_CLOSE, "data-switch"].map((name) => `${name}=${focused.getAttribute(name) ?? ""}`).join("|") : "";
    section.dataset.html = holder.innerHTML;
    section.replaceChildren(...holder.childNodes);
    if (key) [...section.querySelectorAll<HTMLElement>("button, a")].find((b) => ["data-open", "data-do", NET_CLOSE, "data-switch"].map((name) => `${name}=${b.getAttribute(name) ?? ""}`).join("|") === key)?.focus({ preventScroll: true });
};
/** NOT DRAWN AGAIN UNDER A PRESS THAT IS ON ITS WAY inside the panel: once the press is over (press-hold.ts). */
const panelHolds = Object.fromEntries(PANELS.map((which) => [which, pressHold($(`panel-${which}`), window, () => fillPanel(which))])) as Record<(typeof PANELS)[number], PressHold>;
const drawPanels = () => {
    let anyOpen = false;
    for (const which of PANELS) {
        const section = $(`panel-${which}`);
        const open = panel === which && !!who;
        if (open) anyOpen = true;
        section.classList.toggle("open", open);
        section.toggleAttribute("inert", !open);
        if (open) panelHolds[which].draw();
    }
    // (Under an open panel, whichever of the three, the stage takes no key and is not read aloud: panel-stage.ts.)
    stageUnderPanel($("stage"), anyOpen);
    // (Settings shows the same rows: drawn again whenever the panels are.)
    if (settingsPage.up) settingsUi.draw();
};

// (A row of pwa.ts would now read differently: an install became possible, a new build is ready.)
pwa.onChange(() => drawPanels());


document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && panel) return closePanel();
    // (Escape on the store's list, the screen behind its icon: the way back, as its press.)
    if (event.key === "Escape" && storeUp && !active && !asking && !settingsPage.up && !event.defaultPrevented) {
        // (In its search field with something typed, the key is the field's own: it empties it.)
        if (event.target === $("store-find") && sought) return;
        return leaveStore();
    }
    // (Escape, with the window of another app's question up: closed, nothing decided. Heard where the dock's own
    // page has the keys: the title bar, which has them when the window comes up. A key pressed inside the owning
    // app's page is that page's.)
    if (event.key === "Escape" && asking) endAsking(true);
});

// ---------------------------------------------------------------------
// Input.

/** The page of the account in use at its own auth service, shown as an app's page. */
const showRolePage = () => {
    const as = who;
    if (!as) return;
    closePanel();
    const of = inUse(as, rolePath);
    void readSessionAuth().then(() => {
        const service = sessionAuth.known(of)?.answer;
        if (who === as && service) show(service, "/", true, undefined, "pressed");
    });
};
document.addEventListener("click", (event) => {
    const target = event.target as Element;
    // A CRUMB OF THE ROLE'S PATH in the account button: a step back to it (the person: every role is left). The last
    // crumb is where the person is: the press is the button's own, and opens the panel.
    const crumb = target.closest<HTMLElement>("#me [data-crumb]");
    if (crumb?.dataset.crumb && rolePath.length && document.body.dataset.width !== "narrow") return returnRole(crumb.dataset.crumb);
    const t = target.closest<HTMLElement>(`[data-role-enter],[data-role-return],[${NET_CLOSE}],[data-open],[data-do],[data-switch],[data-continue],[data-add],[data-cat],[data-remove-key],[data-changed-key],[data-dismiss-key]`);
    // (A press anywhere else than in what the bar opened closes it. Asked of the path the press came by: a row of
    // pwa.ts that redraws its panel under the press, "Install <network>" in Settings, is no longer in the page by now.)
    if (!t) return void (panel && !event.composedPath().some((node) => node instanceof Element && node.classList.contains("panel")) && closePanel());
    // THE ONE PRESS that enters this device's supervisor as the account (the dock's note, `apart`): a round at the
    // network's sign-in page as that account, at the top, which comes back to this address. For the account the node
    // already names it is the account's own confirmation (its passkey) and no more; nothing here signs anybody in.
    if (t.dataset.roleEnter) return enterRole(t.dataset.roleEnter);
    if (t.dataset.roleReturn) return returnRole(t.dataset.roleReturn);
    // THE CLOSE of an open app, in the network's panel (a key's press says no pointer: `detail` 0).
    if (t.hasAttribute(NET_CLOSE)) return closeApp(t.getAttribute(NET_CLOSE) ?? "", event.detail === 0);
    if (t.dataset.continue) {
        const name = t.dataset.continue;
        if (!who || apart === undefined || !isApp(name) || !partedNote(who, apart).presses.some((press) => press.account === name)) return;
        // (The account module's own round for "this app, as <name>": the same one the account sheet makes.)
        return void account.switchTo(name, { path: placeForRound() });
    }
    if (t.dataset.open) {
        // A tile is a link (it can be opened in another tab); a plain press stays here.
        if ((event as MouseEvent).metaKey || (event as MouseEvent).ctrlKey || (event as MouseEvent).shiftKey) return;
        event.preventDefault();
        closePanel();
        // (The person went somewhere by themselves: a welcome they were in is over.)
        endWelcome();
        if (active) dropWelcomePage(active);
        // A PRESS ON AN APP WHOSE PAGE DID NOT COME UP IS THE SECOND TRY: its frame is made again. (The note over it
        // has no button for that, since one beside the same words read as "this will work now"; asking for the app
        // again is the person's own doing, and what stopped it the first time may be gone.)
        tryAgain(t.dataset.open);
        // (THE PERSON'S OWN PRESS on a row of the dock's: said as that where the app turns out not to be installed.)
        return show(t.dataset.open, t.dataset.path, true, undefined, "pressed");
    }
    // ("<A> opened <B>", the dock's row under the bar: "Back" is A at the place it asked from, the person's own press;
    // "×" only takes the row down.)
    if (t.dataset.do === OPENED_BACK) {
        if (!openedBy) return;
        const back = backOf(openedBy, desk.routes[openedBy.asker]);
        openedBy = undefined;
        closePanel();
        return show(back.app, back.path, true, undefined, "pressed");
    }
    if (t.dataset.do === OPENED_CLOSE) {
        openedBy = undefined;
        return draw();
    }
    // ("Try again", where the Roles section could not be read: it is asked again; the panel stays.)
    if (t.dataset.do === ROLES_AGAIN) return void (who && void roleRows.again(inUse(who, rolePath)));
    // ("Get more apps", under the account's apps in the network's panel: the store's own page.)
    if (t.dataset.do === "net-store") {
        closePanel();
        endWelcome();
        return show(STORE_APP, "/", true);
    }
    // THE STORE, on the landing page: Add (the app is in the account's own list from here on, `addApp`), and one of its categories.
    if (t.dataset.add) return addApp(t.dataset.add);
    if (t.dataset.cat !== undefined) {
        category = categories.includes(t.dataset.cat) ? t.dataset.cat : "";
        drawStore();
        return readStore();
    }
    // ANOTHER ACCOUNT OF THIS DEVICE: the network's own round, at the top, which comes back TO THIS ADDRESS. The dock
    // then starts as that account and every app's frame is loaded anew ("Start", below): the app that was open is
    // opened again where it was, as the new account, and says itself what that place is for them.
    if (t.dataset.switch) return void account.switchTo(t.dataset.switch, { path: placeForRound() });
    // THE PERSON'S OWN PRESS on a published key's row, as the browser says it: the one thing that removes it.
    if (t.dataset.removeKey !== undefined) return removeKeyRow(t.dataset.removeKey, event.isTrusted === true);
    // THE PERSON'S OWN PRESS on a changed key: the one thing that lets this device use it.
    if (t.dataset.changedKey !== undefined) return adoptChangedKey(t.dataset.changedKey, event.isTrusted === true);
    if (t.dataset.dismissKey !== undefined) return dismissChangedKey(t.dataset.dismissKey, event.isTrusted === true);
    switch (t.dataset.do) {
        case "store-back":
            return leaveStore();
        case "desktop":
            closePanel();
            // (Home is the home screen: the store's list, where it was up, is put away.)
            return goHome();
        case "account":
            // (Nobody is signed in: the control is the call to sign in, and a press makes that round,
            // back to this address. Never the account's menu: there is no account.)
            // (Not known yet who is there: the press is not taken.)
            if (!answered) return;
            if (accountControl(who).is === "call") return void account.signIn({ path: placeForRound() });
            return panel === "me" ? closePanel() : openPanel("me");
        case "net":
            // (A visitor with an app in front: back to the dock's own first page, the welcome.)
            if (!who) return showDesktop(true);
            return panel === "net" ? closePanel() : openPanel("net");
        case "intro":
            return panel === "intro" ? closePanel() : openPanel("intro");
        case "intro-drop":
            return void (t.dataset.app && peer.dismiss(t.dataset.app));
        case "reach": {
            // THE ACCOUNT SAYS WHETHER AN APP MAY REACH IT WHILE CLOSED: one of its settings, and the dock is present
            // for the app, or not, from now.
            const app = t.dataset.app;
            if (!who || !settings || !app || !isApp(app)) return;
            const now = settingsNow();
            putSettings({ reach: { ...now?.reach, [app]: !mayReachClosed(now, app) } });
            peer.sync();
            drawPanels();
            return void document.querySelector<HTMLElement>(`#panel-me [data-do="reach"][data-app="${app}"]`)?.focus();
        }
        case BACKGROUND_DO: {
            // THE PERSON TURNS AN APP'S SWITCH "BACKGROUND TRANSACTIONS": the supervisor's to write, on the dock's
            // word that they pressed. What is shown is its list, when that changes; a refusal is said under the row.
            const app = t.dataset.app;
            if (!who || !app || !isApp(app)) return;
            return void backgroundSwitches.now()?.press(app);
        }
        case BACKGROUND_AGAIN:
            // ("Try again", where the supervisor's list of those switches could not be read: the person's press reads it again.)
            return void backgroundSwitches.now()?.again();
        case SIGNED_DO: {
            // THE PERSON TURNS AN APP'S SWITCH "CAN SEE YOUR ACTIVITY": the supervisor's line to write, on the dock's
            // word that they pressed and for how long that row had been in view. What is shown is its list, when that
            // changes; a refusal is said under the row.
            const app = t.dataset.app;
            if (!who || !app || !isApp(app)) return;
            return void signedSwitches.now()?.press(app);
        }
        case SIGNED_AGAIN:
            return void signedSwitches.now()?.again();
        case "media": {
            // THE ACCOUNT SAYS WHETHER AN APP'S FRAME MAY ASK FOR THE CAMERA AND MICROPHONE: one of its settings.
            const app = t.dataset.app;
            if (!who || !settings || !app || !isApp(app)) return;
            const now = settingsNow();
            putSettings({ media: { ...now?.media, [app]: !mayUseMedia(now, app) } });
            drawPanels();
            return void document.querySelector<HTMLElement>(`#settings [data-do="media"][data-app="${app}"]`)?.focus();
        }
        case "close-panel":
            return closePanel();
        case "role-page": {
            // "Sign-in & security": the page of the account in use, AT ITS OWN AUTH SERVICE, whichever the accounts
            // service says that is. The dock shows it as it shows any app's page (`mayShow`: the one app framed
            // that is in nobody's list).
            return showRolePage();
        }
        case "make-account": {
            // "＋ New account", "＋ New shared account": the auth service's own page that makes one, IN THE STAGE, asked
            // for as any app's page is: `show` decides whether it may be framed (roles-hooks.ts `makeAccountWays`).
            const make = makeAccountWays().find((row) => row.id === t.dataset.make);
            if (!who || !make) return;
            closePanel();
            return show(make.app, make.path, true, undefined, "pressed");
        }
        case "account-settings":
            // "Account settings": the accounts service's page of the account in use, IN THE STAGE (a full frame,
            // never in this drop-down), asked for as any app is: `show` decides whether it may be framed.
            if (!who) return;
            closePanel();
            return show(ACCOUNTS_APP, accountSettingsPath(inUse(who, rolePath)), true, undefined, "pressed");
        case "role-copy":
            return copyToRole();
        case "role-back":
            return backRole();
        case "me-settings":
            return openSettingsPage();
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
        case ERASE_ASK:
            // "ERASE WHAT THIS BROWSER KEPT", THE FIRST PRESS: it asks, and erases nothing (erase-core.ts). The keyboard
            // goes to "Cancel": a key pressed twice does not erase.
            eraseModel.ask();
            return focusOnceDrawn(`#settings [data-do="${ERASE_NO}"]`);
        case ERASE_NO:
            eraseModel.cancel();
            return focusOnceDrawn(`#settings [data-do="${ERASE_ASK}"]`);
        case ERASE_YES:
            // THE PERSON'S OWN SECOND PRESS, as the browser says it: the one thing that sends the word. It runs until
            // the supervisor's frame answers; then the keyboard is back on the first press, under which the answer
            // is said, unless the person has gone on to something else meanwhile.
            if (event.isTrusted !== true) return;
            return void eraseModel.yes()?.then(() => {
                const at = document.activeElement;
                if (!at || at === document.body || $("settings").contains(at)) document.querySelector<HTMLElement>(`#settings [data-do="${ERASE_ASK}"]`)?.focus({ preventScroll: true });
            });
        case "ask-close":
            return endAsking(true);
        case "role-approve":
            // THE PERSON'S OWN PRESS on the dock's approval sheet, as the browser says it: the one thing that lets a key be asked for.
            return void (event.isTrusted === true && asking?.approval?.answer(true));
        case "role-left-ok":
            return leftRoleSeen();
        case "role-note-close":
            return roleNoteIs("closed");
        case "role-note-page":
            roleNoteIs("closed");
            return showRolePage();
        case "ask-role-page":
            // (After a send that was not sent: the page of the account in use at its own auth service.)
            endAsking(true);
            return showRolePage();
        case HOST_YES:
            return answerHost(true);
        case HOST_NO:
            return answerHost(false);
        case "host-remove": {
            // THE ACCOUNT TAKES BACK AN APP'S WAY TO A HOST: the line leaves the supervisor's list, and the app's next
            // request there is refused by the supervisor.
            const { app, via, host } = t.dataset;
            if (!who || !carry || !app || !via || !host) return;
            return void carry.outside(app, "outside-remove", { via, host }).then(() => hostLinesKept.read());
        }
        case "host-forget": {
            // THE PERSON TAKES A REFUSAL BACK: the app may ask about that domain again, and is answered as before.
            const { app, domain } = t.dataset;
            if (!who || !settings || !app || !isApp(app) || !isHostDomain(domain)) return;
            settings.set({ hostsRefused: withoutApproval(settings.get().hostsRefused, app, domain) });
            return drawPanels();
        }
        case "unpublished-ok":
            unpublished = undefined;
            return drawUnpublished();
        case "key-round":
            // (The note's one press: the tab goes to the passkey and comes back to this place. key-round.ts.)
            return keys.press();
        case "carried-add": {
            // (The person's own press on "Add to Home" in the dock's line: the app of the dock's own record is put on
            // the home screen, by the home screen's own "Add": `addApp`. Only where the press is offered, by the rule
            // that drew it, and not while the line is held: arrive.ts `carriedPress`. NOTHING ELSE HAPPENS HERE: the
            // dock goes on to the place it kept when the account's own list has the app, `listSaid`; where nothing
            // was written the line stays.)
            const app = carriedPress(carried, { offered: lineAdd, held: carriedHeld !== 0 });
            if (app === undefined) return;
            addApp(app);
            return draw();
        }
        case "carried-no":
            // (The place is let go; the person stays where they are, in the store.)
            carried = undefined;
            return draw();
        case "refused-ok":
            refused = undefined;
            return draw();
        case "block-yes": {
            // THE PERSON BLOCKS THE APP THAT ASKED AGAIN AT ONCE: one of the account's settings, and what that app
            // has up now comes down undecided.
            const app = offer?.askerApp;
            if (!who || !settings || !app) return;
            offer = undefined;
            putSettings({ asks: asksBlocking(asksNow(), app) });
            if (asking?.askerApp === app) return endAsking(true);
            return draw();
        }
        case "block-no":
            offer = undefined;
            return draw();
        case "asks-allow": {
            const app = t.dataset.app;
            if (!who || !settings || !app || !isApp(app)) return;
            putSettings({ asks: asksAllowing(asksNow(), app) });
            return drawPanels();
        }
        case "outside-open":
            return openOutside();
        case "outside-no":
            return refuseOutside();
        case "outside-close":
            return closeOutside();
        case "sign-in":
            if (!answered) return;
            return void account.signIn({ path: placeForRound() });
        case "welcome-store":
            // (The welcome's way to the apps: the store's page, framed as any app's is. `showVisitor`.)
            return show(STORE_APP, "/", true);
        case "switch":
            return void account.switchTo(undefined, { path: placeForRound() });
        case "manage":
            // "Account & keys": in the dock's frame, like an app (desk.ts `KEYS_APP`). While this device's supervisor is
            // not entered as the dock's account no page is shown in the frame, and it is the sign-in page's own tab.
            if (apart !== undefined || !who) return void account.manage({ path: placeForRound() });
            closePanel();
            endWelcome();
            return show(KEYS_APP, undefined, true);
        case "sign-out":
            // (Nothing of a link is kept for whoever is here next.)
            forgetFragment(tabKeeper());
            // (The role the person was in is left with them: the next log-in in this tab starts as the person.)
            forgetKeptRole();
            return void account.signOut();
        case "again":
            // ("Try again", in the place of a value that could not be read: its watch is opened again. The panel stays.)
            return again(t.dataset.again);
        case "stray-again": {
            // (The store could not be asked about the account an address named: asked again, on the person's press.
            // The line says so meanwhile; the answer is acted on as the first would have been: `show`.)
            if (!stray || (stray.kind !== "unasked" && stray.kind !== "unread") || stray.again) return;
            const { app, path } = stray;
            stray = { ...stray, again: true };
            drawDesktop();
            return show(app, path, false);
        }
        case "keys-tab":
            // (The person's own press on the dock's line where "Account & keys" did not come up in its frame: the
            // same keys on the sign-in page, and back to where they were. `keysToTab`.)
            if (active !== KEYS_APP || !silent.has(KEYS_APP)) return;
            return keysToTab(keysBack(keysFrom));
        case "slot-again": {
            // (The person's own press on the dock's note: the frame of the app that did not come up is made anew.)
            if (!active || !silent.has(active)) return;
            const app = active;
            tryAgain(app);
            return show(app, desk.routes[app], false, undefined, "pressed");
        }
        case "slot-reload": {
            // (The person's own press on the dock's cover: the frame is made anew, at the place the dock has.)
            if (!active || !left.has(active)) return;
            const app = active;
            tryAgain(app);
            return show(app, desk.routes[app], false, undefined, "pressed");
        }
        case "note-remove": {
            // (The person's own press on the dock's note over an app that cannot open inside this page: the app is
            // taken off the home screen, by the home screen's own "Remove": `removeApp`. Only where the press is
            // offered, by the rule that drew it: `noteRemove`. FIRST THE HOME SCREEN, so that nothing is in front
            // when the list changes and no page of the app is shown anew (`dropGone`); THEN the one write.)
            if (!who || !active || active === KEYS_APP || !silent.has(active)) return;
            const app = active;
            const offered = noteRemove(app, whyNotShown({ saidWhoAsked: $<HTMLIFrameElement>("opener").contentWindow?.saidWhoAsked }));
            if (!offered || offered.cant !== undefined) return;
            goHome();
            removeApp(app);
            return;
        }
    }
});

// What a frame may say. Anything else is ignored.
window.addEventListener("message", (event: MessageEvent) => {
    const page = pageOfWindow(event.source);
    // THE NETWORK'S SIGN-IN PAGE, IN THE FRAME OF AN APP'S SLOT, ASKS FOR THE TAB: the node sent the app's frame there
    // (the app answers only somebody). Known by the window (this slot's own frame, not an approval page's and not a
    // frame inside it) and by the origin the browser reports, which is that page's and not the app's. Nothing the
    // message carries is used: arrive.ts `signInAsksTab`, `signInAsked`.
    if (page && !page.asked && signInAsksTab(event.origin, originOf("supervisor", here), originOf(page.app, here), event.data)) return void signInAsked(page.app, page.frame);
    // Known by the window this page made, and by the origin the browser reports: the app's own.
    if (!page || event.origin !== originOf(page.app, here)) return;
    const app = page.app;
    // What the app's page asks of the supervisor, carried on a channel opened as that app's view (carry.ts).
    // (Only for an account: a visitor's page has nothing carried, though a supervisor's frame is left from an account before.)
    if (who && carry?.from(page.id, app, event.data)) return;
    // What the app's page asks of the introducer (peer.ts): THE APP IS THIS FRAME'S, whatever the message says. Not
    // for an approval page, which is on top of another app for one decision.
    if (who && !page.asked && peer.from(page.id, app, event.data)) return;
    const m = event.data as { dock?: unknown; type?: unknown; height?: unknown; path?: unknown; title?: unknown; how?: unknown; app?: unknown; want?: unknown; account?: unknown; href?: unknown } | null;
    if (!m || m.dock !== 1 || typeof m.type !== "string") return;
    // AN APPROVAL PAGE, on top of another app: it is told who is signed in and that the dock carries its calls,
    // and nothing else it says is acted on (it has no place in the address, opens nothing, starts no round).
    if (page.asked) {
        const mine = asking?.frame === page.frame ? asking : undefined;
        // (It asks for the word of its load, slot.ts: answered as for an app's frame. It goes nowhere.)
        if (m.type === "ask-word" && mine) {
            const word = slotAsked(mine.slot, event.origin, originOf(app, here));
            if (word !== undefined) page.frame.contentWindow?.postMessage({ dock: 1, type: "word", word }, originOf(app, here));
        }
        if (m.type === "go") page.frame.contentWindow?.postMessage({ dock: 1, type: "refused", path: m.path, why: "not-your-slot" }, originOf(app, here));
        // (HOW TALL THE PAGE IS, as every page under the dock says: the sheet's body is made that tall, within bounds. ask-sheet.ts.)
        if (m.type === "height" && mine) {
            const tall = sheetHeight(m.height);
            if (tall !== undefined) $("ask").style.setProperty("--ask-h", `${tall}px`);
        }
        if (m.type === "hello" && mine) {
            // (Greeted only with the word of its load and the path the dock started; the word with another path
            // is refused, and the window says nothing can be answered here.)
            mine.slot = slotHello(mine.slot, event.origin, originOf(app, here), (m as { word?: unknown }).word, m.path);
            const state = askPage(mine.slot);
            if (state !== "shown") {
                if (state === "gone") {
                    mine.greeted = false;
                    page.frame.hidden = true;
                }
                return;
            }
            mine.greeted = true;
            // (Said after the wait ran out, by a slow page: it is there after all. And only now is it drawn and
            // given presses: until its hello is taken nothing of the frame is shown, dock.css.)
            page.frame.hidden = false;
            delete page.frame.dataset.waiting;
            // (IN A ROLE the description is read and not pressed: the dock's own press is under it. `drawRoleAsk`.)
            if (!mine.role) page.frame.removeAttribute("inert");
            $("ask-body").querySelector(".waiting")?.remove();
            const shown = shownNow(page);
            front.greeted(page.id, shown);
            // (WHO IS SIGNED IN is said by app, `pageSession`, and only once the stack in use is confirmed.)
            whenRoleKnown(() => page.frame.contentWindow?.postMessage({ dock: 1, type: "hello", supervisor: true, ...pageSession(app), carries: CARRIES, preferences: preferences.current, scheme: preferences.scheme, shown: shownNow(page) }, originOf(app, here)));
            drawAsking();
        }
        return;
    }
    // A PAGE THE DOCK DID NOT LOAD (slot.ts `left`: the frame went elsewhere by itself) HAS NO SAY: its place, its
    // title, what it would open are not taken, though the document is of the app's own origin. Only its asking
    // to go on is answered, with the refusal.
    if (left.has(app) && m.type !== "go") return;
    switch (m.type) {
        case ENTER_ACCOUNT:
            // "Switch to it", from the page of the account's own auth service: enter-ask.ts.
            return enterAskedBy(page, m);
        case "keys-ready":
            // ("Account & keys" answers the dock's `keys-open` with its word: with the load's word in its hello,
            // what shows that slot. From any other slot it is nothing: none was sent a `keys-open`.)
            {
                const slot = slots.get(app);
                if (slot) slotIs(app, page.frame, slotKeysReady(slot, event.origin, originOf(app, here), (m as { word?: unknown }).word));
            }
            return void keyboardTo(app);
        case "keys-not-here": {
            // ("Account & keys" answers the dock's `keys-open`, or says later, that ITS KEYS ARE NOT IN THIS FRAME, and
            // drew nothing. Taken only from the slot the dock opened as its keys view, at that page's origin, with the
            // word of that `keys-open` (slot.ts `slotKeysNotHere`): from any other slot or origin it is nothing. Then
            // the tab goes to that page's own keys, with the place the person was at as the way back; or, if they
            // have gone elsewhere meanwhile, only the frame is taken away. desk.ts `keysElsewhere`.)
            const slot = slots.get(app);
            const taken = app === KEYS_APP && !!slot && slotKeysNotHere(slot, event.origin, originOf(app, here), (m as { word?: unknown }).word);
            const ruling = keysElsewhere({ taken, inFront: app === active, from: keysFrom });
            if (ruling.does === "round") return keysToTab(ruling.back);
            if (ruling.does === "drop") {
                dropKeys();
                draw();
            }
            return;
        }
        case "ask-word": {
            // THE PAGE ASKS FOR THE WORD OF ITS LOAD (its library, as it starts; or one that started after the load
            // and never heard the post). Answered to this slot's own frame window, for the app's origin, only while
            // the frame has loaded no more than once and the word lives (slot.ts `slotAsked`). Never posted again
            // by the dock's own doing.
            const slot = slots.get(app);
            const word = slot && slotAsked(slot, event.origin, originOf(app, here));
            if (word !== undefined) tell(app, { type: "word", word });
            return;
        }
        case "go": {
            // THE PAGE ASKS TO GO ON TO ANOTHER PAGE OF ITS APP (slot.ts `goRuling`): heard from this slot's own frame
            // window and the app's own origin (held above). THE DOCK LOADS IT, at the app's origin, IN A NEW FRAME
            // in the app's slot: the frame that asked is taken away with its document (what it had open through
            // the dock goes with it, as at any load), and the new one is shown when the word of its load comes
            // back: its hello is the confirmation, nothing is said to the page that asked. A refusal is said to
            // it, with the reason; the dock shows nothing.
            const slot = slots.get(app);
            if (!slot) return;
            const ruling = goRuling({ path: m.path, named: m.app, app, keys: app === KEYS_APP, slot, asking: !!asking && asking.askerApp === app, isRoute });
            // (The path is said back EXACTLY as it was asked: the page's library finds what it asked by it.)
            if ("why" in ruling) return void tell(app, { type: "refused", path: m.path, why: ruling.why });
            return void loadAnew(app, page.frame, ruling.go);
        }
        case "hello": {
            greeted.set(app, Date.now());
            // (THE WORD OF THIS LOAD COMES BACK, WITH THE PATH THE DOCK STARTED, from a document of the app's own
            // origin in the slot's own frame: the one thing that shows a slot, slot.ts. The word with another path
            // is refused and the slot covered; a hello with no word, or another, lifts nothing. Only a page that
            // is shown is told who is signed in.)
            {
                const slot = slots.get(app);
                if (slot) {
                    const now = slotHello(slot, event.origin, originOf(app, here), (m as { word?: unknown }).word, m.path);
                    slotIs(app, page.frame, now);
                    // ("ACCOUNT & KEYS", ITS HELLO TAKEN: now, and not before, the page is told it is the dock's own
                    // keys view, in this slot and in no other; it answers `keys-ready` with this word. Posted for
                    // the supervisor's origin, which is this slot's app's.)
                    const keys = keysOpens(slot, now);
                    if (keys !== undefined) tell(app, { type: "keys-open", word: keys });
                }
                if (slots.get(app)?.greeted !== true) return;
            }
            // (THE LOOK: the account's preferences, which every page under the bar takes from this word; `scheme` is
            // what they come to here, for a page built against the library from before them.)
            // (TO A VISITOR'S PAGE: nobody, and no supervisor. `helloTo`.)
            // (SHOWN OR NOT: a page loaded in the back, or under a hidden tab, starts knowing it; `tellShown` says every change.)
            const shown = shownNow(page);
            front.greeted(page.id, shown);
            // (WHO IS SIGNED IN is said by app, `pageSession`, and only once the stack in use is confirmed.)
            whenRoleKnown(() => tell(app, { type: "hello", ...helloTo(who, !!carry), ...pageSession(app), carries: CARRIES, preferences: preferences.current, scheme: preferences.scheme, shown: shownNow(page) }));
            return void keyboardTo(app);
        }
        case "waiting-sent": {
            // THE HOST'S OPTIONAL QUESTION, which any app may ask: "what is waiting that I sent as this account?". The
            // app is this frame's (the dock's own word), the account is the one in use; the answer is whatever the
            // account's service says, and the app is told nothing of who asks. An app that never asks still works.
            const id = (m as { id?: unknown }).id;
            if (!who || typeof id !== "number") return;
            const account = inUse(who, rolePath);
            return void roles.sentAndWaiting(account, app).then((items) => tell(app, { type: "waiting-sent", id, account, items }), () => tell(app, { type: "waiting-sent", id, account, items: [] }));
        }
        case "working-on": {
            // A QUESTION AN ACCOUNT SERVICE'S PAGE ASKS THE DOCK: "is account X working on sending this action?". It
            // is routed to X's own auth service, whichever that is; its line and link are passed back as they are.
            // NO ANSWER: nothing is said back, and the page shows nothing.
            const said = m as { id?: unknown; account?: unknown; action?: { sender?: unknown; service?: unknown; method?: unknown; data?: unknown } };
            if (!who || typeof said.id !== "number" || !isApp(said.account) || !isApp(said.action?.sender) || !isApp(said.action?.service) || typeof said.action?.method !== "string") return;
            const id = said.id;
            const account = said.account;
            return void roles.workingOn(account, { sender: said.action.sender, service: said.action.service, method: said.action.method, data: said.action.data }).then((answer) => answer && tell(app, { type: "working-on", id, account, ...answer }), () => undefined);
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
                    kept.local.setItem(ICONS_KEY, JSON.stringify(icons));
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
            // (AN ADDRESS OF THE DOCK THAT NAMES AN APP'S PLACE, as a post's permalink does: that app, at that place.
            // The asking app's own place is a move of its own; another app's is opened as any other is. desk.ts `placeInDock`.)
            if (m.app === DOCK_APP) {
                const place = placeInDock(m.path);
                if (!place) return homeAsked(app);
                return place.app === app ? show(app, place.path, true) : openFor(app, place.app, place.path);
            }
            return openFor(app, m.app, isRoute(m.path) ? m.path : undefined);
        case "leave":
            // The app in front shows a page of its own at the top of the tab: only an app whose host keeps its own
            // address (desk.ts `appMayLeave`). For any other app that page is a place in the dock, in its own frame.
            if (app !== active) return;
            if (appMayLeave(app, m.href, here)) return void location.assign(m.href);
            {
                const place = leaveInDock(app, m.href, here);
                if (place) show(app, place.path, true);
            }
            return;
        case "open-link":
            // A link in the app in front that opens a tab of its own: the frame may open no window, so the dock
            // does, for an ordinary web address, and the browser allows it only while the person's press is fresh.
            // ONE THAT NAMES ANOTHER APP THE DOCK SHOWS IS SHOWN HERE, whatever window the link asked for: a window
            // of its own is, for an installed dock, the person handed to their browser (the owner met exactly that
            // at the store's "Open", 2026-12-11). AN APP'S OWN ADDRESS IS NEVER OPENED (desk.ts `linkWay`): a place of
            // another app is asked for as any app is (`openFor`); a place of THIS app, which asked for a second tab,
            // gets a tab AT THE DOCK'S ADDRESS for it. Only an ordinary web address, or a host that keeps its own
            // address, gets a tab as it is.
            if (app !== active || typeof m.href !== "string" || m.href.length > MAX_ROUTE) return;
            {
                const at = appAt(m.href, here);
                if (at && at.app !== app && isListed(at.app)) return show(at.app, at.path, true, app);
                const way = linkWay(m.href, here);
                if (way?.way === "dock" && way.app !== app) return openFor(app, way.app, way.path);
            }
            return ownTab(m.href);
        case "account":
            // THE APP'S PAGE ASKS FOR SOMEBODY (the library's own call to sign in; pressed for or not: the words do not
            // say, and the dock does not ask). By who the dock KNOWS is there (arrive.ts `pageAskGets`). AN ACCOUNT:
            // its own panel, for the app in front, as before. A VISITOR: taken as the sign-in page's own asking is
            // (`signInAsked`): this slot's own frame, the dock's own round, once for a place, and the dock's words over
            // the place meanwhile and after. NOT KNOWN YET: nothing. No round is started here, and nothing the
            // message carries is read but that it is this asking.
            if (pageAsksSignIn(m.want)) {
                const gets = pageAskGets(knownWho(answered, who));
                if (gets === "round") return signInAsked(app, page.frame);
                return void (gets === "panel" && app === active && openPanel("me"));
            }
            // The person pressed, in the app in front, for a round only a top-level page can make.
            if (app !== active) return;
            if (m.want === "manage") return show(KEYS_APP, undefined, true);
            // "Account & keys" asks for the tab: for the passkey (always used on the vault's own page) or a step of the sign-in page (desk.ts `keysMayGo`).
            if (m.want === "go") return void (app === KEYS_APP && keysMayGo(m.href, here) && location.assign(m.href));
            if (m.want === "sign-out") return openPanel("me");
            return;
        case "host":
            // A host outside the network: see "a host outside the network".
            return askHost(app, m as HostAsked);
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

/** THE ADDRESS DECIDES WHAT IS IN FRONT: Back and Forward, and the dock's own return from a view it could not show (`keysToTab`). */
const byAddress = () => {
    const at = parse(location.pathname, location.search, location.hash);
    // (Back or Forward during a welcome, to anywhere but the step it stands at: the person left it.)
    if (desk.welcome && welcomeStep()?.app !== at?.app) endWelcome();
    if (at && !who) show(at.app, frames.has(at.app) ? undefined : at.path, false);
    else if (at) {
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
};
window.addEventListener("popstate", () => byAddress());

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

/** (`slot`: the approval page's frame is under the same rule as an app's, slot.ts: a word for its load, the path the dock started, one load.) */
type Asking = Asked & {
    frame: HTMLIFrameElement;
    greeted: boolean;
    timer: number;
    slot: Slot;
    /** IN A ROLE: "pending" while the stack is unwound (`runRelay`); an object: refused, and why (approvals.ts `RoleRefusal`: the dock's title, the reason somebody else gave apart from it). Undefined: no role. */
    role?: (RoleRefusal & { page?: boolean }) | "pending";
    /** In a role: the relay along the path (roles-core.ts), the layers whose page was shown (Back goes to the last), and the layer whose page is up. */
    relay?: Relay;
    shown?: number[];
    /** (`reason`: why the layer's plugin asks, where it said so: its own words, drawn over its page. approvals.ts `layerBody`) */
    layer?: { account: string; service: string; no: number; reason?: string } | undefined;
    /** A send in a role (`askRole`): how the app that sent is answered. The window has no page of another app's. */
    /** A send in a role: how many rungs of the stack it unwinds (from the person up). */
    rungs?: number;
    roleSend?: { reply(answer: { result: "proposed" | "sent" } | { refused: string }): void };
    /** In a role: the vault is signing. */
    busy?: boolean;
    /** In a role: THE DOCK'S OWN APPROVAL SHEET is up (no layer showed a page of its own), with the way its press is heard; and that the person approved. */
    approval?: { sheet: ApprovalSheet; answer(yes: boolean): void };
    approved?: boolean;
    /** In a role: what the page of the layer in turn said for its plugin (it is asked again with it); whether that page is up; how many times it asked. */
    said?: string;
    pageUp?: boolean;
    asks?: number;
};
let asking: Asking | undefined;

/** The dock's words over an approval page: both apps by their accounts first (arrive.ts `askingWords`). */
const wordsOfAsking = (of: { app: string; askerApp: string }) => askingWords({ app: of.app, name: appOf(of.app)?.name ?? "", asker: { app: of.askerApp, name: appOf(of.askerApp)?.name ?? "" } });

const drawAsking = () => {
    if (!asking) return;
    const words = wordsOfAsking(asking);
    $("ask-mark").replaceChildren(mark(asking.app, appOf(asking.app)?.name ?? asking.app));
    $("ask-app").textContent = words.app;
    $("ask-why").textContent = words.why;
    $("ask-x").setAttribute("aria-label", words.close);
    $("ask-x").title = words.close;
    const waiting = $("ask-body").querySelector(".waiting");
    if (asking.greeted) waiting?.remove();
    drawRoleAsk();
};

// ---------------------------------------------------------------------
// SENDS IN A ROLE (spec section 6, and "Each layer's approval is its own window"). What an app sends while a role is
// in use is not the person's to send. EACH ACCOUNT ON THE PATH HAS ITS OWN AUTH SERVICE, AND EACH ASKS ON ITS OWN
// PAGE, in this one window whose body changes: the account in use's first, handed the whole of what is sent; what
// it answers goes to the service of the account nearer the person; last the person, who signs one transaction.
//
// THE DOCK'S PART, AND NO MORE: the title bar (who asks), the step strip of the path's names, Back to the layer
// before, Cancel, and the person's own last press. It composes no plan and counts nobody's approvals.
// THE TARGET APP'S OWN DESCRIPTION of what is sent stays above, as its own page, and takes no press in a role (its
// own "Approve" would send as the person). The asking app's call is answered "proposed" (or "sent", or the refusal).
const drawRoleAsk = () => {
    const had = document.getElementById("ask-role");
    const hadStrip = document.getElementById("ask-strip");
    const mine = asking;
    if (!mine || !who || mine.role === undefined) {
        had?.remove();
        hadStrip?.remove();
        $("ask").removeAttribute("data-layer");
        return;
    }
    const refused = typeof mine.role === "object" ? mine.role : undefined;
    const layer = mine.layer;
    // THE STEP STRIP: the account in use first, "You" last, the layer in turn marked.
    const strip = mine.relay
        ? el("ol", { id: "ask-strip", "aria-label": "The steps of this send" }, ...stripOf(mine.relay, roles.nameOf).map((step) => el("li", { "data-account": step.account, "data-state": step.state, ...(step.state === "now" ? { "aria-current": "step" } : {}) }, step.label)))
        : undefined;
    if (strip && hadStrip) hadStrip.replaceWith(strip);
    else if (strip) $("ask-body").before(strip);
    else hadStrip?.remove();
    // THE TITLE BAR: who asks. A layer: its auth service, for its account. Refused: why, in the dock's words.
    // (THE RUNGS UNWOUND IN THIS SEND, in order, and no more of the stack: a deeper rung's own service sends as the rung below it.)
    const unwound = rolePath.slice(0, mine.rungs ?? rolePath.length);
    if (refused) {
        $("ask-app").textContent = refused.title;
        $("ask-why").textContent = `${pathWords(who, unwound)} · asked by ${namedApp(mine.askerApp, appOf(mine.askerApp)?.name ?? "")}`;
    } else if (layer) {
        // (THE ICON IS THE ASKING SERVICE'S OWN, as the name beside it is.)
        $("ask-mark").replaceChildren(mark(layer.service, appOf(layer.service)?.name ?? layer.service));
        // (THE DOCK'S OWN SENTENCE says whose page follows, for whom it asks and about what: approvals.ts `layerWords`.)
        const words = layerWords({ service: layer.service, name: appOf(layer.service)?.name ?? "", forWhom: layer.account === who ? "you" : roles.nameOf(layer.account), asker: { app: mine.askerApp, name: appOf(mine.askerApp)?.name ?? "" }, path: pathWords(who, unwound) });
        $("ask-app").textContent = words.app;
        $("ask-why").textContent = words.why;
    } else if (mine.approval) {
        // (THE DOCK'S OWN SHEET: whose send it is, said first.)
        $("ask-app").textContent = mine.approval.sheet.title;
        $("ask-why").textContent = `${pathWords(who, unwound)} · asked by ${namedApp(mine.askerApp, appOf(mine.askerApp)?.name ?? "")}`;
    } else if (mine.roleSend) {
        // (No layer's page is up: a layer is being asked, or the vault signs. The dock's own plain words.)
        $("ask-app").textContent = `Sending as ${roles.nameOf(mine.relay?.order[0] ?? inUse(who, rolePath))}`;
        $("ask-why").textContent = `${pathWords(who, unwound)} · asked by ${namedApp(mine.askerApp, appOf(mine.askerApp)?.name ?? "")}`;
    }
    const root = had ?? el("div", { id: "ask-role" }, el("div", { id: "ask-layer-box" }), el("div", { id: "ask-approve" }), el("div", { id: "ask-role-foot" }));
    if (!had) $("ask").append(root);
    root.dataset.outcome = refused ? "refused" : "";
    $("ask").dataset.layer = layer?.account ?? "";
    // THE LAYER'S OWN PAGE, in a frame of its own: made once for each time a layer's turn comes, never moved.
    const box = root.children[0] as HTMLElement;
    const key = layer ? String(layer.no) : "";
    if (box.dataset.key !== key) {
        box.dataset.key = key;
        // (WHY THE LAYER ASKS, where its plugin said so, stands over its page, set apart as the service's own: approvals.ts `layerBody`.)
        box.replaceChildren(...(layer ? layerBody(el, { account: layer.account, service: layer.service, name: roles.nameOf(layer.account), reason: layer.reason }) : []));
    }
    // THE DOCK'S OWN APPROVAL (roles-core.ts `mustApprove`): every action the app asked for, in order, each with its
    // argument behind a closed "Details". Drawn once for each time it is up (a redraw does not close what was opened).
    const approval = !refused && !layer ? mine.approval : undefined;
    const list = root.children[1] as HTMLElement;
    list.hidden = !approval;
    // (THE DOCK'S OWN SENTENCE of what "Approve" does stands over the list, and each action's line is set apart as the app's own naming: approvals.ts `approvalBody`.)
    if (!approval) list.replaceChildren();
    else if (!list.childElementCount) list.replaceChildren(...approvalBody(el, approval.sheet));
    const back = !!mine.shown?.length && !mine.busy;
    (root.children[2] as HTMLElement).replaceChildren(
        // (REFUSED, AND A REASON WAS GIVEN: it is the service's own, under the dock's line of who gave it; the title over it is the dock's.)
        ...(refused?.said ? [refusalSaid(el, refused.said)] : []),
        el(
            "div",
            { class: "row" },
            // (ONE PRIMARY ACTION: "Approve", where the dock's sheet is up. Keys are asked for only after it.)
            ...(approval ? [el("button", { class: "press", type: "button", "data-do": "role-approve", id: "ask-role-approve" }, approval.sheet.approve)] : []),
            el("button", { class: `press${refused ? "" : " quiet"}`, type: "button", "data-do": "ask-close", id: "ask-role-close" }, refused ? "Close" : approval ? approval.sheet.cancel : "Cancel"),
            ...(refused?.page ? [el("button", { class: "press quiet", type: "button", "data-do": "ask-role-page", id: "ask-role-page" }, `See ${roles.nameOf(inUse(who, rolePath))}'s page`)] : []),
            ...(back ? [el("button", { class: "press quiet", type: "button", "data-do": "role-back", id: "ask-role-back" }, "Back")] : []),
        ),
    );
};
let layerNo = 0;
/** What the vault signed for sends in a role since the dock started: for a walk (how many keys, of how many needed). */
const roleSigned: { account: string; keys: number; needed: number }[] = [];
/**
 * THE STACK IS UNWOUND from the layer in turn (roles-core.ts `Relay`). Each account's auth service, the person's own
 * like any other, is asked to wrap what it is handed, told its parent on the stack. WHETHER IT ASKS OR ANSWERS AT
 * ONCE IS ITS OWN BUSINESS: the dock keeps no list of which does which. One that names its page has the page put in
 * the window AND IS HANDED THE WHOLE, if and only if it is that account's own auth service as the accounts service
 * says it (`mayHandWhole`). AN ACTION FOR THE PARENT: the parent's turn. A SET OF KEYS: it ends here if the vault
 * holds enough of them (`keysToSign`), the vault signs, and the transaction goes out; too few, and nothing is sent
 * and the layer's own page says why.
 */
const runRelay = async (mine: Asking, person: string): Promise<void> => {
    for (;;) {
        const relay = mine.relay;
        if (!relay) return;
        const still = () => asking === mine && who === person && mine.relay === relay;
        const refuse = (refusal: RoleRefusal, page?: boolean) => {
            mine.layer = undefined;
            mine.role = { ...refusal, ...(page ? { page } : {}) };
            drawAsking();
        };
        const account = relay.order[relay.at];
        const turn = relaySends(relay);
        const parent = parentOf(relay);
        // (A layer that cannot be asked: nothing is sent, and the window says so.)
        const said = await roles.wrap(account, turn, parent, mine.said).catch((e: unknown) => String((e as Error)?.message ?? e));
        delete mine.said;
        if (!still()) return;
        if (typeof said === "string") return refuse(notAsked(roles.nameOf(account), said));
        if ("page" in said) {
            // (WHICH SERVICE IS THE ACCOUNT'S OWN could not be asked: that is not "this is not its own", and it is said as it is.)
            const asked = await roles.authServiceOf(account).then(
                (answer) => ({ answer }),
                () => undefined,
            );
            if (!still()) return;
            if (!asked) return refuse(refusedPlainly(`Nothing was sent: which sign-in service is ${roles.nameOf(account)}'s own could not be asked`));
            const own = asked.answer;
            // NOT THAT ACCOUNT'S OWN AUTH SERVICE: it is shown nothing, and nothing is sent.
            if (!mayHandWhole(said.page, own)) return refuse(refusedPlainly(`${namedApp(said.page.service, "")} is not ${roles.nameOf(account)}'s own sign-in service: it was shown nothing`));
            // (A layer that asks again and again is not gone on with.)
            if ((mine.asks = (mine.asks ?? 0) + 1) > MAX_LAYER_ASKS) return refuse(refusedPlainly(`Nothing was sent: ${roles.nameOf(account)} kept asking`));
            mine.layer = { account, service: said.page.service, no: ++layerNo, ...(said.page.reason ? { reason: said.page.reason } : {}) };
            mine.role = "pending";
            drawAsking();
            const frame = document.getElementById("ask-layer") as HTMLIFrameElement | null;
            if (!frame) return;
            const heard = await roles.openPage(frame, said.page, { account, parent, whole: turn });
            if (!still()) return;
            // (WHAT ITS PAGE GAVE AS ITS REASON is the page's own: never the window's title.)
            if ("refused" in heard) return refuse(refusedBy(roles.nameOf(account), heard.refused, "page"));
            // WHAT ITS PAGE SAID goes back to its plugin: it is asked again, for its answer.
            mine.said = heard.said;
            mine.pageUp = true;
            continue;
        }
        const answer = said.answer;
        const frame = mine.pageUp ? (document.getElementById("ask-layer") as HTMLIFrameElement | null) : null;
        if ("refused" in answer) return refuse(refusedBy(roles.nameOf(account), answer.refused, "service"));
        if ("parentActions" in answer) {
            const next = relayOn(relay, answer.parentActions);
            if (!next) return refuse(refusedPlainly("Nothing was sent: there is nobody further to send it"));
            if (mine.pageUp) (mine.shown ??= []).push(relay.at);
            mine.pageUp = false;
            mine.asks = 0;
            mine.relay = next;
            continue;
        }
        // BEFORE ANY KEY IS USED: where no layer on the way showed the person a page of its own, the dock shows its
        // own sheet, and the vault is asked for nothing until "Approve" (roles-core.ts `mustApprove`,
        // `keysAfterApproval`). "Cancel" closes the window, and the app's call is refused as any closed window's is.
        const went = await keysAfterApproval(
            mustApprove(relay, { shown: mine.shown ?? [], pageUp: !!mine.pageUp, approved: !!mine.approved }),
            () =>
                new Promise<boolean>((answer) => {
                    mine.approval = { sheet: approvalOf(relay, roles.nameOf, (added) => namedApp(added, appOf(added)?.name ?? "")), answer };
                    drawAsking();
                    document.getElementById("ask-role-approve")?.focus({ preventScroll: true });
                }),
            () => roles.vaultHolds(answer.keys, account, person),
        );
        delete mine.approval;
        if (!still() || !went.approved) return;
        mine.approved = true;
        const held = went.keys;
        const keys = keysToSign(answer, held);
        if (!keys) {
            // THE VAULT HOLDS TOO FEW: nothing is sent. The layer's own page says why; one that asked on no page has the dock's plain line.
            if (frame) return roles.pageTold(frame, { needed: answer.needed, held: held.length });
            return refuse(refusedPlainly(`Nothing was sent: this device cannot sign as ${account === person ? "you" : roles.nameOf(account)}`));
        }
        mine.busy = true;
        drawAsking();
        const needed = answer.needed;
        return void roles.sign(person, turn, keys, relay.at > 0 ? relay.order[relay.at - 1] : undefined).then(
            async ({ id }) => {
                if (asking !== mine) return;
                roleSigned.push({ account, keys: keys.length, needed });
                // SENT, OR PROPOSED: asked of the layers above the one that signed, AFTER the send (an owned account's
                // actions ran in that transaction; a shared account's wait). Where one cannot be asked: by position.
                const result = await relayAnswerAsked(relay, roles.workingState).catch(() => relayAnswer(relay));
                if (asking !== mine) return;
                if (mine.roleSend) mine.roleSend.reply({ result });
                else carry?.roleAnswer(mine, { result });
                // (And said to the asking page as the dock's own word, for a page that listens: which proposal, of which account.)
                tell(mine.askerApp, { type: "role-sent", answer: result, id, account: relay.order[0] });
                if (result === "proposed") roleNote("proposed", proposedWords(roles.nameOf(relay.order[0])));
                delete mine.roleSend;
                endAsking(true);
            },
            (e: unknown) => {
                if (asking !== mine) return;
                mine.busy = false;
                // THE NODE'S REFUSAL HAS NONE OF THE SERVICE'S OWN WORDS (only that the authorization failed): they are
                // not shown as a reason. A plain line, and the way to the page of the account in use at its own
                // service, which says how things stand there. (Kept for whoever debugs.)
                console.debug(`dock: a send in a role was not sent: ${String((e as Error)?.message ?? e).slice(0, 300)}`);
                refuse(refusedPlainly(`It was not sent as ${roles.nameOf(relay.order[0])}`), true);
            },
        );
    }
};
/**
 * THE DOCK'S OWN SMALL NOTICE after a send in a role became a proposal: the app that sent may well say "Saved".
 * It says what happened and has the press to the account's page at its own auth service.
 */
let roleNoteUp: RoleNote | undefined;
let roleNoteTimer = 0;
/** The notice as it is now (roles-core.ts `roleNoteAfter`), drawn: one that stays is taken down by a close or a change of role only. */
const roleNoteIs = (what: Parameters<typeof roleNoteAfter>[1]) => {
    roleNoteUp = roleNoteAfter(roleNoteUp, what);
    if (!roleNoteUp) {
        clearTimeout(roleNoteTimer);
        document.getElementById("role-note")?.remove();
    }
};
const roleNote = (kind: Parameters<typeof roleNoteOf>[0], words: string) => {
    document.getElementById("role-note")?.remove();
    clearTimeout(roleNoteTimer);
    const up = (roleNoteUp = roleNoteOf(kind, words, Date.now()));
    const note = el("div", { id: "role-note", role: "status" }, el("span", {}, up.words), ...(up.page ? [el("button", { class: "link", type: "button", "data-do": "role-note-page" }, "See it")] : []), el("button", { class: "link", type: "button", "data-do": "role-note-close", "aria-label": "Close" }, "×"));
    document.body.append(note);
    if (up.until !== undefined) roleNoteTimer = window.setTimeout(() => roleNoteUp === up && roleNoteIs({ now: Date.now() }), up.until - Date.now());
};
/** How many times in a row one layer's page may be put up for one send. */
const MAX_LAYER_ASKS = 3;
/**
 * AN APP SENDS WHILE A ROLE IS IN USE (the supervisor's frame says so and holds the app's call: `ROLES_SUBMIT`,
 * below). The one window is opened with no page of another app's in it: the stack is unwound in it, and the app's
 * call is answered when it is over.
 */
const askRole = (app: string, actions: Action[], reply: NonNullable<Asking["roleSend"]>["reply"], rungs = rolePath.length) => {
    const person = who;
    if (!person || !rolePath.length) return reply({ refused: "no role is in use" });
    if (asking) return reply({ refused: "another question is open" });
    if (active !== app || !frames.has(app)) return reply({ refused: "only the app in front sends" });
    const frame = document.createElement("iframe");
    frame.hidden = true;
    const mine: Asking = { app, askerApp: app, request: `role-send-${++layerNo}`, channel: "", asker: -1 as Asked["asker"], frame, greeted: true, timer: 0, slot: slotMade(freshWord(), "/"), roleSend: { reply } };
    asking = mine;
    // (`rungs`: an ordinary app's send unwinds the whole stack; that of a deeper rung's own service, told the rung
    // directly below it, unwinds from that rung downward.)
    const path = rolePath.slice(0, rungs);
    if (!path.length) return reply({ refused: "no role is in use" });
    mine.rungs = path.length;
    const viewOnly = viewRefusal(person, path, roles.nameOf);
    // THE STACK THE PERSON ENTERED, and no other way to the account, is what is unwound.
    const relay = viewOnly ? undefined : relayStart(person, path, actions);
    $("ask-body").replaceChildren();
    $("ask").dataset.own = "1";
    if (relay) {
        mine.role = "pending";
        mine.relay = relay;
        void runRelay(mine, person);
    } else mine.role = refusedPlainly(viewOnly ?? `${roles.nameOf(inUse(person, path))} cannot send this from here`);
    drawAsking();
    draw();
    underAsking(true);
};
// A LEGACY PAGE'S FRAME ASKS, before each call of its page: is this app used in a role just now? "role": what its
// plugins send is the dock's to unwind. "none": no role is in use, or the app is the auth service of an account ON
// THE STACK IN USE (the frame's reading of the chain, `roleAuth`; never the registry's rows): it acts for the person.
// "unknown": a stack the frame has not confirmed yet; nothing is sent meanwhile.
window.addEventListener("message", (event: MessageEvent) => {
    const m = event.data as { type?: unknown; id?: unknown; app?: unknown } | null;
    if (!m || m.type !== "ROLES_ASK" || typeof m.id !== "string" || event.origin !== originOf("supervisor", here) || !event.source || !isApp(m.app)) return;
    const slot = frames.get(m.app)?.contentWindow;
    if (!slot || (event.source as Window).parent !== slot) return;
    // (BEFORE THE NETWORK HAS ANSWERED WHO IS SIGNED IN nothing is known of a role either: "unknown", and nothing is sent.)
    const word: ReturnType<typeof roleWordFor> = roleLeft || !answered ? { role: "unknown" } : roleWordFor(who, rolePath.map((step) => step.account), roleConfirmed, roleAuth, m.app);
    (event.source as Window).postMessage({ type: "ROLES_ASK_REPLY", id: m.id, role: word.role, ...(word.role === "role" ? { as: word.as } : {}) }, event.origin);
});
// THE SUPERVISOR'S FRAME ASKS, before it signs what an app's plugin sends: is a role in use? None: it signs as it
// always did. One: the send is the dock's to unwind, and the frame holds the app's call until it is over. Heard only
// from a window of the supervisor's own origin. WHO MAY ASK, AND WHAT IS ANSWERED BEFORE THE STACK IS READ, is
// submit-asked.ts (a send that is held; no role in use; and the dock's own frame asking for an app that has no frame
// under the dock, which is always answered at once, and refused while a role is in use): from there on only the
// question of an app that has a frame, while a role is in use.
window.addEventListener("message", (event: MessageEvent) => {
    const m = submitAsked(event, {
        supervisor: () => originOf("supervisor", here),
        page: window,
        isApp,
        slotOf: (app) => frames.get(app)?.contentWindow,
        held: () => sendHold(who, rolePath.map((step) => step.account), roleConfirmed, roleLeft ? roleLeft.name : null),
        acting: () => (who && rolePath.length ? roles.nameOf(rolePath[rolePath.length - 1].account) : null),
    });
    // (Somebody is signed in wherever a role is in use: the stack is theirs.)
    if (!m || !who) return;
    const back = m.back;
    // THE RUNG IT UNWINDS FROM is the dock's own reading of the stack for this app; the account the frame says the
    // plugin was told (`as`) must be that one, or nothing is sent.
    const word = roleWordFor(who, rolePath.map((step) => step.account), roleConfirmed, roleAuth, m.app);
    if (word.role !== "role") return back(word.role === "none" ? { role: false } : { role: true, done: true, ok: false, words: "The account you act as is still being confirmed. Try again in a moment" });
    const sender = word.as;
    // WHAT WAS HANDED, READ STRICTLY (submit-read.ts): the actions, each one that another app's plugin added marked
    // with that app (the dock's sheet is then always due, and says who added which); a list of adding apps that does
    // not fit, or names the sign-in service of an account on the stack, is not read.
    const read = sendRead(m, { who, sender, isApp, auth: roleAuth });
    back({ role: true });
    if (!read) return back({ role: true, done: true, ok: false, words: NOT_READ });
    // (HOW each adding app said the person allowed its action: kept for whoever debugs. Shown nowhere; nothing is decided by it.)
    if (read.apps.length) console.debug(`dock: ${m.app} sends in a role with actions added by ${read.apps.map((added) => `${added.service} (${added.how})`).join(", ")}`);
    // BEFORE IT GOES ON THE FRAME CONFIRMS THE STACK AGAIN (roles-core.ts `sendAfterConfirm`): a person taken out of
    // the account since they entered it sends nothing as it.
    const app = m.app;
    const madeIn = rolePath.map((step) => step.account);
    void reconfirm().then(() => {
        const stopped = sendAfterConfirm(madeIn, rolePath.map((step) => step.account), roleLeft ? roleLeft.name : null, roleConfirmed, roles.nameOf);
        if (stopped) return back({ role: true, done: true, ok: false, words: stopped });
    askRole(app, read.actions, (answer) => back({ role: true, done: true, ...("result" in answer ? { ok: true, result: answer.result, words: answer.result === "proposed" ? proposedWords(roles.nameOf(sender)) : `as ${roles.nameOf(sender)}` } : { ok: false, words: answer.refused }) }), word.rungs);
    });
});
/** Back: to the last layer whose page was shown. What the layers after it answered is forgotten, and it asks again. */
const backRole = () => {
    const mine = asking;
    const person = who;
    const to = mine?.shown?.pop();
    if (!mine || !person || !mine.relay || to === undefined || mine.busy) return;
    mine.relay = relayBack(mine.relay, to);
    mine.role = "pending";
    mine.pageUp = false;
    mine.asks = 0;
    delete mine.said;
    void runRelay(mine, person);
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
    //
    // ONE AT A TIME, AND AN APP THE ACCOUNT BLOCKED IS SHOWN NOTHING (arrive.ts `askRuling`). The app in question is
    // the one WHOSE PAGE ASKS (`askerApp`, the dock's own frame), not the one whose page would answer. Its word is
    // read from the settings as they are NOW, at every request: "Allow again" holds from the next request, with
    // nothing loaded again.
    //
    // THE RULING ITSELF IS `asks`' (ask-waits.ts `askWaits`, below): the page goes up (`putUp`), or the request is
    // refused, or, where the one reason against the page is that the dock has not yet asked the store and the chain
    // about the owning app's account, it WAITS while the dock asks, and is ruled on again with the answers.
    asks.take(asked);
};
/** THE OWNING APP'S APPROVAL PAGE GOES UP in the dock's window, over the app in front: the request was ruled "show" (`asks`). */
const putUp = (asked: Asked) => {
    if (!who) return;
    const frame = document.createElement("iframe");
    frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-forms");
    frame.title = wordsOfAsking(asked).title;
    // (As an app's frame: not drawn, and given no press or key, until its hello is taken.)
    frame.dataset.waiting = "1";
    frame.toggleAttribute("inert", true);
    const owner = originOf(asked.app, here);
    const approve = `/approve.html?${new URLSearchParams({ request: asked.request, user: who })}`;
    const mine: Asking = { ...asked, frame, greeted: false, timer: 0, slot: slotMade(freshWord(), pathAsRead(owner, approve)) };
    asking = mine;
    frame.src = `${owner}${approve}`;
    /** The dock's own words in the window, in place of a page that is not there (never came, or went elsewhere). */
    const noPage = () => {
        const words = wordsOfAsking(mine);
        frame.hidden = true;
        if ($("ask-body").querySelector(".waiting")) return;
        $("ask-body").prepend(
            el(
                "div",
                { class: "waiting" },
                el("p", {}, words.noPage),
                el("p", { class: "hint" }, words.undecided),
                el("button", { class: "press", "data-do": "ask-close" }, words.back),
            ),
        );
    };
    frame.addEventListener("load", () => {
        // (As for an app's frame: the word at the first load, for the owning app's origin. A later load is the
        // page's own doing: nothing of it is shown, and the window says nothing can be answered here.)
        if (asking !== mine) return;
        mine.slot = slotLoaded(mine.slot);
        const word = posts(mine.slot);
        if (word !== undefined) return void frame.contentWindow?.postMessage({ dock: 1, type: "word", word }, owner);
        mine.greeted = false;
        noPage();
    });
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
        noPage();
    }, HELLO_WAIT_MS + 1500);
    $("ask").style.removeProperty("--ask-h");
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
    underAsking(true);
};
/** THE TWO ASKINGS, as an approval page and a block put them (`asks`, `blocksAsked`): the shared flights, and what is kept of the store's answer. */
const askStoreAbout = (app: string) => storeFlights.ask(app, () => asked(hooks.app(app)).then((answer) => ({ answer }), () => undefined));
const keepStoreAbout = (app: string, answer: StoreCard | null) => {
    storeAskedOf.add(app);
    if (answer) noteCards([answer]);
};
const askChainAbout = (app: string) =>
    standingFlights.ask(app, () => {
        const as = who;
        let asks = 0;
        return askTillAnswered(
            () => (asks++, roles.standingOf(app)),
            () => who === as && asks < STORE_ASKS,
            (asked) => new Promise((go) => window.setTimeout(go, nextWait(asked - 1))),
        );
    });
/**
 * THE ROWS OF THE ACCOUNT'S PANEL THAT MAKE AN ACCOUNT are drawn only where the dock would frame their page (`mePanel`;
 * account-ways.ts), and for a service in nobody's list that rests on where its account stands. So the chain is asked
 * for them (roles-hooks.ts `makeWaysAsker`, where it is tested without a page): ONCE WHEN THE DOCK HAS STARTED AS THE
 * ACCOUNT (`start`), so that the panel opens whole and no row comes in above another a moment later; and at a panel's
 * opening only for a row that still has no answer (`openPanel`). ONE REQUEST OF THE CHAIN each time, with no second
 * try and no clock: the asking a page's would share (`standingFlights`), its answer kept as a page's is (`standings`).
 * What it costs is fixed by the list: a request for each row's service and one for each owner above it.
 */
const waysAsked = makeWaysAsker<Standing>({
    rows: makeAccountWays,
    standing: (app) => standings.get(app),
    askChain: (app) => standingFlights.ask(app, () => roles.standingOf(app).then((answer) => ({ answer }), () => undefined)),
    keepChain: (app, answer) => void standings.set(app, answer),
    kept: () => {
        // (WHERE THE ACCOUNT STANDS IS KEPT NOW: what waited for it is decided, `settle`. And the row is drawn, in its place.)
        settle();
        drawPanels();
    },
});
/**
 * A BLOCK ON AN APP OUTSIDE THE ACCOUNT'S LIST (what-goes.ts `blockAsker`, where it is tested without a page;
 * gofractally/psibase#3428). Whether the block stays rests on where the app's account stands, and nobody asks the
 * chain that unless a page of the account is opened. So once the account's list is read (`listSaid`) the dock asks:
 * the store first, then the chain, THE SAME TWO ASKINGS AS FOR A PAGE, kept the same way, with their time limit;
 * once for an app and a load of the dock, and never for an account with no block outside its list.
 */
const blocksAsked = blockAsker<StoreCard | null, Standing>({
    known: () => knownNow(),
    said: () => ({
        account: (app) => mayBeAccount(app, accountNumber),
        storeNamed: (app) => storeKnown.has(app),
        storeAsked: (app) => storeAskedOf.has(app),
        storeAsking: (app) => storeFlights.flies(app),
        offered: menuOffers,
        standing: (app) => standings.get(app),
    }),
    askStore: askStoreAbout,
    keepStore: keepStoreAbout,
    askChain: askChainAbout,
    keepChain: (app, answer) => void standings.set(app, answer),
    settle: () => settle(),
});
/**
 * WHAT THE DOCK DOES WITH A REQUEST FOR AN APPROVAL, with everything it reads and does handed over (ask-waits.ts
 * `askWaits`, where it is tested without a page): things as they are at each asking, the two askings `show` puts
 * for a page of an account (`storeFlights`, `standingFlights`: the same askings, kept the same way), and what
 * the dock then does. THE CHAIN IS ASKED AS FOR A PAGE: a few times where it cannot be asked (`STORE_ASKS`), and
 * not on for another account.
 */
const asks = askWaits<Asked, StoreCard | null, Standing>({
    state: () => ({
        asking: !!asking,
        active,
        loaded: (app) => frames.has(app),
        mayShow,
        mayAsk: (app) => mayAsk({ asks: asksNow() }, app),
        last: (app) => askedAt.get(app),
        at: Date.now(),
        listRead: appsRead && listRead(),
        account: (app) => mayBeAccount(app, accountNumber),
        storeNamed: (app) => storeKnown.has(app),
        storeAsked: (app) => storeAskedOf.has(app),
        storeAsking: (app) => storeFlights.flies(app),
        offered: menuOffers,
        standing: (app) => standings.get(app),
    }),
    where: (asked) => ({ who, inUse: who ? inUse(who, rolePath) : undefined, frame: pages.get(asked.asker)?.frame, front: active, roleLeft: !!roleLeft }),
    askStore: (app) => askStoreAbout(app),
    keepStore: (app, answer) => keepStoreAbout(app, answer),
    askChain: (app) => askChainAbout(app),
    keepChain: (app, answer) => {
        standings.set(app, answer);
        // (WHERE THE ACCOUNT STANDS IS KEPT NOW: what waited for it is decided. `settle`.)
        settle();
    },
    show: putUp,
    // (Drawn by `drawBar`: `refused`, `offer`.)
    refused: (asked, why) => void (refused = { app: asked.app, askerApp: asked.askerApp, ...(why === "unchecked" ? { unchecked: true as const } : {}) }),
    offer: (askerApp) => void (offer = { askerApp }),
    noted: (askerApp, at) => void askedAt.set(askerApp, at),
    undecided: (asked) => void carry?.undecided(asked),
    draw: () => draw(),
});

/**
 * WHAT IS UNDER THE WINDOW TAKES NO PRESS AND NO KEY while it is up: everything in the stage but the window itself is
 * `inert` (the app's frame, and whatever the dock shows there), so Tab does not walk into the app behind and a
 * screen reader does not read it. The dimmed part of the window lies over it and has no handler: a press on it does
 * nothing. Where the keys were is kept, and they go back there when the window is gone.
 */
let keysWere: HTMLElement | null = null;
const underAsking = (on: boolean) => {
    underAsk = on;
    // (A frame the dock covers stays inert when the window goes: `slotIs`.)
    for (const child of $("stage").children) if (child.id !== "ask" && !SHEET_ROOTS.includes(child.id)) child.toggleAttribute("inert", on || underBackground || (child instanceof HTMLIFrameElement && !!child.dataset.waiting));
    if (on) {
        // (The dock's question about background transactions may be up: it waits from here on (`drawBackground`), and this window is not under it.)
        $("ask").removeAttribute("inert");
        keysWere = document.activeElement instanceof HTMLElement && document.activeElement !== document.body ? document.activeElement : null;
        $("ask").querySelector<HTMLElement>("header")?.focus({ preventScroll: true });
    } else {
        const back = keysWere;
        keysWere = null;
        if (back?.isConnected) back.focus({ preventScroll: true });
    }
};

/** The approval page comes down. `undecided`: the person closed it, and the supervisor is told nothing was decided. */
const endAsking = (undecided: boolean) => {
    const was = asking;
    if (!was) return;
    asking = undefined;
    // (When the app's last approval ended, by the dock's own clock: `askRuling`.)
    askedAt.set(was.askerApp, Date.now());
    underAsking(false);
    clearTimeout(was.timer);
    $("ask").classList.remove("hold");
    // (A send in a role that was not gone on with: View is told so in the dock's words; a role's window closed
    // undecided is refused as any is. `goRole` has said its own answer before it comes here.)
    // (A send in a role, `askRole`: the app's call is answered by the dock; the supervisor showed no page for it.)
    if (was.roleSend) was.roleSend.reply({ refused: typeof was.role === "object" ? was.role.told : "It was not gone on with" });
    else if (undecided && typeof was.role === "object") carry?.roleAnswer(was, { refused: was.role.told });
    if (undecided && !was.roleSend) carry?.undecided(was);
    $("ask").removeAttribute("data-own");
    document.getElementById("ask-role")?.remove();
    document.getElementById("ask-strip")?.remove();
    $("ask").removeAttribute("data-layer");
    forget(was.frame);
    was.frame.remove();
    $("ask-body").replaceChildren();
    draw();
};

// ---------------------------------------------------------------------
// BACKGROUND TRANSACTIONS (the rules: background-core.ts; the supervisor's part: Supervisor BACKGROUND-SEND.md, "For
// Home"). An app's page asks whether it may submit transactions while the person presses nothing. Which apps may is
// THE SUPERVISOR'S RECORD; the dock's part is three things, each through the dock's hooks and through nothing else:
//   THE QUESTION, on a sheet of the dock's own over the stage (background.tsx): THE DOCK'S OWN FIXED SENTENCES say
//   what is approved, and the app's reason stands under them set apart as the app's own text. One at a time. It is
//   not drawn while another window or question of the dock's is up (`covered`): one thing is asked at a time, and
//   its moment starts when it is in view.
//   THE SWITCHES, in Settings › Apps (background-settings.ts): the supervisor's live list, watched while Settings is
//   up (`draw`), and turned by the person's press there.
//   THE NOTICE of each transaction an app submitted so, in a list under the bar (background.tsx).
// AN APP IS NAMED AS EVERY SENTENCE OF THE DOCK'S NAMES ONE (arrive.ts `namedApp`: the account first, what its
// listing calls it in the dock's own quotation marks). NOTHING HERE SIGNS ANYTHING, and nothing runs on a clock.
//
// THE RECORD OF WHAT THIS BROWSER SENT (the rules: signed-core.ts; the supervisor's part: Supervisor SIGNED-LOG.md,
// "For Home") is drawn beside it, in the same three places and through the same hooks:
//   THE QUESTION whether an app may read the record, on a sheet of the dock's own (signed.tsx), in the dock's fixed
//   words alone. THE TWO SHEETS TAKE TURNS (`sheets`, sheet-turns.ts): one question at a time, in the order they came.
//   THE SWITCH "Can see your activity", in Settings › Apps (signed-settings.ts), for each app that has a line.
//   THE NOTICE that a transaction was applied as the account which this browser did not send, first in the list of
//   notices; a press on it opens the app that may read the record (`show`: the one rule for framing an app). What
//   was applied while Home was closed joins that line: asked of the supervisor once when the notice starts for who is
//   signed in (`drawBackground`: another account, another notice), and the supervisor is told what the person has
//   seen of it. Nothing of that is asked on a clock.
const sheets = sheetTurns();
const backgroundSheet = mountBackground($("bg-root"), sheets);
const signedSheet = mountSigned($("signed-root"), sheets);
const backgroundNotice = mountNotices($("bg-notice-root"));
const backgroundApp = (app: string) => {
    const known = appOf(app) as App | undefined;
    const icon = known?.icon ?? icons[app];
    return { name: namedApp(app, known?.name ?? ""), label: known?.name ?? app, ...(icon ? { icon } : {}) };
};
/** The switches, watched while Settings shows them; each change of what they show draws Settings again. */
const backgroundSwitches = switchesWhileShown(hooks, () => drawPanels());
const signedSwitches = signedSwitchesWhileShown(hooks, () => drawPanels(), () => performance.now());
/**
 * The rows of the switches "Can see your activity" are in view while Settings shows the section they are in, in the
 * document the person is looking at: said whenever that may have changed (`draw`, and the document's own word).
 */
const signedRowsSeen = () => void signedSwitches.now()?.seen(settingsPage.up && document.visibilityState === "visible" && shownFor(settingsWanted() ?? { word: "" }, document.body.dataset.width === "narrow", rolePath.length > 0).section === BACKGROUND_SECTION);
document.addEventListener("visibilitychange", signedRowsSeen);
/**
 * "ERASE WHAT THIS BROWSER KEPT", the last card of Settings' "General" (the rules: erase-core.ts; the rows:
 * erase-settings.ts). The supervisor's frame does it, at the dock's word, and answers; "Erased" is said on that answer
 * only. ONCE ALL OF IT IS GONE what Settings last read of the supervisor's list of hosts holds no longer
 * (`hostLinesKept.unread`); its two live lists above say themselves.
 */
const eraseModel = erasing(
    hooks,
    () => drawPanels(),
    () => hostLinesKept.unread(),
);
/** Whether Settings shows the section that card is in. */
const eraseInView = () => settingsPage.up && shownFor(settingsWanted() ?? { word: "" }, document.body.dataset.width === "narrow", rolePath.length > 0).section === "general";
/**
 * The keyboard goes to `selector` ONCE THE PRESS'S OWN CLICK HAS REACHED THE WINDOW: a pane's draw that waited for the
 * press to be over is made there (press-hold.ts), before this is heard, so the control is the one that was drawn. No
 * clock: the same click.
 */
const focusOnceDrawn = (selector: string) => window.addEventListener("click", () => document.querySelector<HTMLElement>(selector)?.focus({ preventScroll: true }), { once: true });
/** Which of the dock's own sheets is up. */
const sheetUp = { background: false, signed: false };
/** What is under a sheet takes no press and no key while it is up; when it goes, what is under the dock's approval window, and a frame the dock covers, stay as they are (`underAsking`, `slotIs`). */
const underSheet = (sheet: keyof typeof sheetUp) => (up: boolean) => {
    sheetUp[sheet] = up;
    underBackground = sheetUp.background || sheetUp.signed;
    for (const child of $("stage").children) if (!SHEET_ROOTS.includes(child.id)) child.toggleAttribute("inert", underBackground || (child.id !== "ask" && (underAsk || (child instanceof HTMLIFrameElement && !!child.dataset.waiting))));
};
const [underBackgroundSheet, underSignedSheet] = [underSheet("background"), underSheet("signed")];
/** The sheets and the notices, for who is signed in on this device as themselves; for nobody: none, and nothing is heard. */
const drawBackground = () => {
    if (!who || apart !== undefined) {
        backgroundSheet.clear();
        signedSheet.clear();
        return backgroundNotice.clear();
    }
    // (ONE THING IS ASKED AT A TIME: while the dock's approval window or its bar is up, a sheet waits.)
    const covered = !$("ask").hidden || !$("bar").hidden;
    backgroundSheet.draw(who, hooks, { app: backgroundApp, under: underBackgroundSheet, covered });
    signedSheet.draw(who, hooks, { app: backgroundApp, under: underSignedSheet, covered });
    // (A press on the notice of a transaction this browser did not send opens the app that may read the record, as any app is opened.)
    backgroundNotice.draw(who, who, hooks, { app: backgroundApp, named: (app) => backgroundApp(app).name, capacity: () => (fuel && fuel !== "none" && fuelFull ? fuelFull : undefined), open: (app) => show(app, undefined, true) });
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
 * `unchecked`: OR THE DOCK COULD NOT CHECK whether that app's page may be shown (the store or the chain could not be
 * asked: ask-waits.ts). The bar then says only that, and has no press to the store.
 */
let refused: { app: string; askerApp: string; unchecked?: true } | undefined;
/**
 * AN APP THAT ASKED AGAIN AT ONCE (arrive.ts `askRuling`, `ASK_AGAIN_MS`): the dock offers, in its own bar, to block
 * its requests. Only the ASKING app is kept here: the app whose page would have answered has no part in it. Until
 * the person presses Block or "Not now", goes to another app, or the app leaves the account's list.
 */
let offer: { askerApp: string } | undefined;
/**
 * When each app's page last had an approval put up, ended or refused because one was up: this page's memory only.
 * (And when a request of its page that WAITED for the dock's own asking ended, whichever way: arrive.ts `waitedRuling`.)
 */
const askedAt = new Map<string, number>();
/**
 * WHAT THE ACCOUNT ALLOWED OR REFUSED AN APP DOES NOT OUTLIVE THE APP'S REMOVAL, AND DROPPING IT SIGNS NOTHING (desk.ts
 * `goneApps`, where the way is tested without a page; gofractally/psibase#3494, #3428). That the app may reach the
 * account while closed and may use the camera and microphone go once the list is read and the app is not
 * in it; a block of its requests, once the dock knows it may not frame the app. Dropped HERE (this page's memory and a
 * note on this device), holding at once (`settingsNow`); the account's settings file is not written for it: writing
 * is a transaction of the account's, and the person pressed nothing. The drop rides the next settings write the
 * person causes (`putSettings`), and the note is then cleared. (Removed and added again on another device between
 * two reads here: this device never saw it gone, and what it kept for the app stays.)
 */
const dropped = goneApps({ account: () => who, store: () => kept.local });
/** THE ACCOUNT'S SETTINGS AS THEY HOLD NOW: without what was dropped here. What an app may do is read of this, never of the settings themselves. */
const settingsNow = (): HomeSettings | undefined => dropped.now(settings?.get());
/** Which apps are blocked NOW. */
const asksNow = (): Record<string, boolean> | undefined => settingsNow()?.asks;
const dropAppSettings = () => {
    // (A BLOCK ONLY FOR AN APP THE DOCK KNOWS IT MAY NOT FRAME, `goesNow`: one it does not know of yet keeps its block,
    // and the offer about it stays, until the answer is kept. gofractally/psibase#3428.)
    const goes = goesNow();
    if (offer && goes.offer) offer = undefined;
    dropped.drop(goes);
};
/**
 * A SETTINGS WRITE THE PERSON CAUSED (a press): what was dropped here rides in it. THE STARS OF BEFORE ARE NEVER
 * WRITTEN, whoever hands them in (a copy of the person's own settings into a role's holds them): what an account's
 * settings hold of them stays as it is (starred.ts).
 */
const putSettings = (values: Partial<HomeSettings>) => {
    if (!settings) return;
    const riding = dropped.riding(settings.get());
    settings.set(withoutStars({ ...riding, ...values }));
};
/** What an app asked for and the person has not answered yet. */
let wanted: { app: string; id: number; href: string; origin: string } | undefined;
let outside: (Outside & { opened: OpenedWindow; host: string; named: boolean; watch: number }) | undefined;

const fillBar = () => {
    const bar = $("bar");
    // WHERE IT STANDS (approvals.ts `barPlace`, `putBar`; issue 3421): WHILE A REQUEST WINDOW IS UP, IN THE WINDOW'S
    // OWN COLUMN, OVER ITS HEAD, so that it does not lie over who asks, why, and the "×"; else in the page's body,
    // where it stood. Moved only where its place differs. It is part of the bar's draw, so it waits as the draw
    // does while a press is on its way in the bar (`pressBar`).
    putBar(bar, barPlace(!$("ask").hidden), { window: { in: $("ask"), before: $("ask").querySelector<HTMLElement>("header") }, body: { in: document.body, before: $("carried") } });
    if (wanted) {
        const host = new URL(wanted.href).host;
        bar.replaceChildren(...outsideQuestion(el, outsideWords({ app: wanted.app, name: appOf(wanted.app)?.name ?? "", host }), host));
    } else if (hostWanted) {
        // THE DOCK'S OWN QUESTION (approvals.ts `hostQuestion`): the app by its account first, as every sentence of the
        // dock's names one; WHO REGISTERED THE DOMAIN, from the Hosts registry and from nowhere else (the question
        // is not drawn for a domain no host registered, `askHost`, and it does not call anything "a host" on an
        // app's word); and WHAT ALLOWING MEANS, in sight (outside.ts `ALLOWING_MEANS`). A network with no name of its
        // own is "this network"; a host under the network's own root is asked about like any, and is not said to be
        // outside. Neither answer takes a press for a moment after the question appears (`answerHost`).
        bar.replaceChildren(...hostQuestion(el, { app: hostWanted.app, name: appOf(hostWanted.app)?.name ?? "", domain: hostWanted.domain, claimants: hostWanted.claimants, ...(underRoot(hostWanted.domain, here) ? {} : { outside: brand.name ?? networkName ?? "this network" }) }, hostHeld()));
    } else if (offer) {
        // (A phone has no room for the sentence: the short one, and "Not now" is a close control of 44.)
        const narrow = document.body.dataset.width === "narrow";
        bar.replaceChildren(...blockOffer(el, blockWords({ app: offer.askerApp, name: appOf(offer.askerApp)?.name ?? "" }, narrow), narrow));
    } else if (refused) {
        const words = refusedWords({ app: refused.app, name: storeKnown.get(refused.app)?.name ?? "", asker: { app: refused.askerApp, name: appOf(refused.askerApp)?.name ?? "" }, listed: storeKnown.has(refused.app), ...(refused.unchecked ? { unchecked: true } : {}) });
        // (The person's own press: the store's page of the app, where they may add it. `show`, "pressed".)
        bar.replaceChildren(...refusedLine(el, words, { app: STORE_APP, path: storePage(refused.app) }));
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
/** (Not drawn again under a press that is on its way in it: once the press is over, press-hold.ts.) */
const pressBar = pressHold($("bar"), window, fillBar);
const drawBar = () => pressBar.draw();

// ---- A HOST OUTSIDE THE NETWORK (hosts-core.ts has the rule; the owner's ruling of 2026-12-12)
//
//   1. AN APP ASKS (`dock.hosts.allow(domain, { ask: true })`), and only the
//      app in front is heard, and only just after the person pressed
//      something (hosts-core.ts `allowStep`). THE DOCK THEN READS THE HOSTS
//      REGISTRY: a domain no host registered is refused with no question.
//      For one that is registered THE DOCK ASKS THE PERSON, in its own
//      bar, naming the app, the domain and the account(s) that registered
//      it. Only their press on Allow writes (app, domain) into the
//      account's settings. One question at a time, and its buttons take
//      no press for a moment after it appears.
//      "DON'T ALLOW" IS KEPT TOO: the dock does not ask about (app, domain)
//      again until the person takes the refusal back in Settings.
//   2. AFTER THAT THE DOCK MAKES THE APP'S REQUESTS to that domain, each
//      checked again against the settings as they are then: to
//      `https://x-files.<domain>` only, GET or POST, a path of the host's
//      own, no cookie, no redirect followed, bodies bounded. The answer
//      goes to the app that asked and to no other. The dock reads none of
//      it and keeps none of it.
//   3. TAKEN BACK IN SETTINGS, where every approval is listed.
// A domain of this network is never asked about here: an app reaches those
// itself.

type HostAsked = { id?: unknown; op?: unknown; domain?: unknown; ask?: unknown };
/** What an app asked and the person has not answered yet. */
let hostWanted: { app: string; id: number; domain: string; claimants: string[]; since: number; as: string } | undefined;
/** An app's question the registry is being read for: no other is begun meanwhile. */
let hostLooking = false;
/** The question's buttons take no press yet: the asking page chose when it came up (as for `ASK_HOLD_MS`). */
const hostHeld = () => !!hostWanted && Date.now() - hostWanted.since < ASK_HOLD_MS;

/** The question is taken down and its app told no; nothing is kept, for nobody refused (hosts-core.ts `questionStep`). */
const dropHost = () => {
    const want = hostWanted;
    if (!want) return;
    hostWanted = undefined;
    draw();
    tell(want.app, { type: "host-allowed", id: want.id, allowed: false, why: "not-asked" });
};

const answerHost = (yes: boolean) => {
    const want = hostWanted;
    const step = questionStep(want, { press: true, who: who ?? undefined, now: Date.now(), holdMs: ASK_HOLD_MS });
    if (step === "go") return dropHost();
    if (!want || step !== "answer") return;
    hostWanted = undefined;
    draw();
    // A REFUSAL IS KEPT: the app is not heard on this domain again until the person takes it back in Settings.
    if (!yes && who && settings) settings.set({ hostsRefused: withApproval(settings.get().hostsRefused, want.app, want.domain) });
    if (!yes || !who || !carry) return tell(want.app, { type: "host-allowed", id: want.id, allowed: false });
    // "ALLOW" IS THE SUPERVISOR'S TO WRITE: the line the person was shown, and how long the question was up, on the
    // dock's own channel for that app. The app is told only what the supervisor answered (written before it is told:
    // its plugin's next request finds the line).
    void carry.outside(want.app, "outside-add", { via: want.app, host: hostOf(want.domain), shown_ms: Date.now() - want.since }).then((answer) => tell(want.app, { type: "host-allowed", id: want.id, allowed: answer.ok, ...(answer.ok ? {} : { why: answer.why }) }));
};

const askHost = (app: string, m: HostAsked) => {
    if (typeof m.id !== "number") return;
    const id = m.id;
    const refuse = (reason: "not-approved" | "refused" | "failed", why: string) => tell(app, { type: "host-refused", id, reason, why });
    if (!who || !settings) return refuse("refused", "nobody is signed in");
    if (m.op === "allow") {
        // ANY HOST, under this network's root or outside it: one rule, each needs its line.
        if (!isHostDomain(m.domain)) return refuse("refused", "not the domain of a host");
        const domain = m.domain;
        const no = (why: string) => tell(app, { type: "host-allowed", id, allowed: false, why });
        if (!carry) return no("not-registered");
        // (Whether the person pressed is read now: the answers awaited below come after the browser forgot.)
        const pressed = pressedNow(navigator);
        const as = who;
        const refusals = settings;
        return void carry
            .outside(app, "outside-list")
            .then((answer) => {
                if (who !== as) return undefined;
                // Asked of the person only for the app they are looking at, one question at a time, only after a
                // press of theirs, and never again after "Don't allow" (hosts-core.ts `allowStep`). A list the
                // supervisor does not give is one with no line.
                const step = allowStep({
                    allowed: answer.ok && hasLine(linesOf(answer.lines, app), app, domain),
                    refused: refusals.get().hostsRefused,
                    app,
                    domain,
                    ask: m.ask === true,
                    inFront: app === active,
                    busy: !!hostWanted || !!wanted || hostLooking,
                    pressed,
                });
                if (step === "allowed") return void tell(app, { type: "host-allowed", id, allowed: true });
                if (step !== "look-up") return void no(step);
                // THE REGISTRY, BEFORE THE PERSON: read through the Hosts app's own plugin, as that app's view would.
                // A domain nobody registered, or a registry that does not answer, is refused here and no question
                // is drawn.
                hostLooking = true;
                return hooks.claimants(domain).catch(() => [] as string[]);
            })
            // ONLY A HOST THE ACCOUNT ITSELF LISTS AS ITS OWN (the registry's `hosts_of`, its first sixteen) is put to
            // the person: a domain some other host registered is refused here, and no question is drawn. A list
            // that cannot be read is no list.
            .then(async (claimants) => (claimants?.length ? { claimants, mine: await hooks.myHosts().catch(() => [] as string[]) } : { claimants, mine: [] as string[] }))
            .then(({ claimants: registered, mine }) => {
                if (!registered) return;
                hostLooking = false;
                if (who !== as || app !== active || hostWanted || wanted) return no("not-asked");
                if (!registered.length) return no("not-registered");
                const claimants = ownHosts(registered, mine);
                if (!claimants.length) return no("not-your-host");
                hostWanted = { app, id, domain, claimants, since: Date.now(), as };
                window.setTimeout(draw, ASK_HOLD_MS + 20);
                draw();
            });
    }
    // (A request to a host is not the dock's to make: a plugin's `host::outside` is the one path, XFILES.md.)
    return refuse("refused", "not something the dock does");
};

const wantOutside = (app: string, m: { id?: unknown; href?: unknown }) => {
    if (typeof m.id !== "number") return;
    const to = outsideAddress(m.href, here);
    if (!to || wanted || outside || hostWanted) return void tell(app, { type: "window-refused", id: m.id, why: to ? "another window is open" : "not an address of another network" });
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

/** Nothing of another app's state is watched any longer (the account changes), and whoever waited for some of it is answered that it was not said. */
const stopWatches = () => {
    stopFigures();
    for (const stop of [listWatch, featuredWatch, changedWatch, ...membersHeard.values()]) stop?.();
    listWatch = featuredWatch = changedWatch = undefined;
    listAgain = featuredAgain = undefined;
    storeCant = undefined;
    membersHeard.clear();
    // (And what the start of the account before did with its list is not done for this one's.)
    listKnown = undefined;
};
let begun = false;
const start = (account_: string | null) => {
    if (begun && account_ === who) return;
    begun = true;
    // Another account (or nobody): nothing of the last one stays loaded, and nothing of its figures stays in the bar.
    unloadAll();
    closePanel();
    // (What was watched was the account before's: none of it is watched any longer, and nobody waits for it.)
    stopWatches();
    carry?.forgetOwn();
    fuel = undefined;
    money = undefined;
    figuresShown = false;
    rows = undefined;
    changedKeys = [];
    changedMore = false;
    fullApps = [];
    changedUnread = false;
    changedSaid = "";
    changedBusy = "";
    rowBusy = "";
    rowSaid = "";
    rowsUnread = false;
    sysToken = 0;
    active = undefined;
    stray = undefined;
    pending = undefined;
    carried = undefined;
    // (The dock's list is the account's own: nothing of the last account's stays. `takeSettings`, below, takes this
    // account's, and what is known of it.)
    apps = [];
    appsRead = false;
    settingsRead.clear();
    putDown.clear();
    storeKnown.clear();
    storeAskedOf.clear();
    storeAsking.clear();
    standings.clear();
    accountAsking.clear();
    // (An asking of the account before's is nobody's any more, and no request waits for one: ask-waits.ts.)
    storeFlights.clear();
    standingFlights.clear();
    asks.clear();
    // (No block of the account before is asked about any more, and each of this one's is asked about anew.)
    blocksAsked.clear();
    // (Nor a row of the account's panel: an answer of the account before's is kept for nobody. Asked anew, below.)
    waysAsked.clear();
    refused = undefined;
    offer = undefined;
    featured = [];
    listed = undefined;
    listedMore = false;

    category = "";
    storeUp = false;
    sought = "";
    $<HTMLInputElement>("store-find").value = "";
    // (Another account, or nobody: the last one's connection to the introducer is closed and nothing of it is kept.)
    if (who !== account_) peer.reset();
    // (Another account, or nobody: no role of the last one is in use. The account's own stack, kept across a reload of
    // this page, is taken up again; the supervisor's frame confirms it or it is left: `sayRole`, below.)
    // (Only for an account the network has answered, and only what was kept under it: roles-core.ts `stackOnStart`.)
    rolePath = stackOnStart(knownWho(true, account_), (account) => kept.tab.getItem(ROLE_KEY(account)));
    roleAuth = [];
    roleConfirmed = false;
    // (A notice of the account before is not this one's to acknowledge.)
    roleLeft = null;
    document.getElementById("role-left")?.remove();
    // (Whoever waited to be told who is signed in looks again: `shownTo`, `whenRoleKnown`.)
    for (const go of roleWaiters.splice(0)) go();
    roleRows.forget();
    openedBy = undefined;
    roleSaid = "";
    roleNoteIs("role-changed");
    // (And what could not be read was the stack before: the count and the asking again are that stack's.)
    roleUnread = 0;
    roleUnreadSaid = false;
    window.clearTimeout(roleRetry);
    sessionAuth.forget();
    who = account_;
    // (THE NETWORK HAS ANSWERED WHO IS SIGNED IN: only now is anything asked for that account.)
    answered = true;
    // (The dock's hooks are told before anything is asked: a question still on its way for the account before is over,
    // answered to nobody, as the supervisor's channels of that account are closed above.)
    hooks.began(who);
    // (The dock's channel to its own plugin is open from here on: the host's state is said on it, `onHostState`.)
    if (who) carry?.listen(DOCK_APP);
    void readSessionAuth();
    // (And where the service of each row of the account's panel that makes an account stands: asked now, once, so
    // that the panel opens whole. `waysAsked`.)
    if (who) void waysAsked.run();
    // THE NOTICE of a published key that is not this device's: looked for once the dock has settled, by one read
    // (the rows and the host's marks; the vault is not asked and nothing is sent). Where the supervisor's frame is
    // not there yet, the account's panel reads it when it is opened.
    // (The network's name and logo as its profile says them: read for an account, never for a visitor. brand.ts.)
    if (mayAskApps(who)) brand.read(who);
    if (who) window.setTimeout(() => readKeyRows(true), KEY_NOTICE_AFTER_MS);
    // (What the supervisor's frame said was said of the dock as it was: it is asked again, below.)
    device = undefined;
    apart = undefined;
    returning = false;
    unpublished = undefined;
    drawUnpublished();
    // (The note that this device cannot sign was the account's before: it is not this one's.)
    keys.forget();
    desk = who ? deskFor(stored, who, rolePath) : emptyDesk();
    // (Somebody is signed in: what was kept of a visitor taken to sign in from a place is let go. arrive.ts `visitorRound`.)
    if (who) forgetSent(tabKeeper());
    // (WHETHER A WELCOME APPLIES is known at once only where nothing asks for one: desk.ts `welcomeOnStart`. Decided
    // below, once the account's list is drawn: `welcomeDecided`.)
    welcomeKnown = who ? welcomeOnStart(location.pathname, location.search, desk.welcome) : "decided";
    takeSettings();
    draw();
    drawDesktop();
    if (!who) {
        // A VISITOR AT AN APP'S ADDRESS: the app's page, framed (`showVisitor`).
        const at = parse(location.pathname, location.search, location.hash);
        // (Kept in this tab as where they were going: if they come back with an account, new or theirs, it is here.)
        if (at) placeForRound();
        if (at) show(at.app, at.path, false);
        return;
    }
    carry ??= startCarrier(originOf("supervisor", here), {
        tell: (id, message, transfer) => {
            const shown = pages.get(id);
            shown?.frame.contentWindow?.postMessage(message, originOf(shown.app, here), transfer ?? []);
        },
        who: () => who,
        // (IN A ROLE a page is told the role account, never the person: roles-core.ts `appSession`.)
        shownTo: shownTo,
        onStack: (account) => rolePath.some((step) => step.account === account),
        present: (asked) => ask(asked),
        unpublished: (why) => {
            unpublished = why === "" ? undefined : why;
            drawUnpublished();
        },
        // (This device could not sign for the account in a call of that app's page, or signed: key-round.ts.)
        keyNeeded: (said) => keys.heard(said),
        dismiss: (app, request) => {
            // (Decided while the request still waited for the dock's own asking: nobody waits, and its page does not go up when the answer comes.)
            asks.dismissed(app, request);
            if (asking && asking.app === app && asking.request === request) endAsking(false);
        },
        // (Not for any app while this device's supervisor is not entered as the dock's account. Who an app's own
        // host is entered as is not asked: the channel is the dock's account's, and the supervisor holds it to that.)
        // (The dock itself is one of them: its own plugin keeps its settings file.)
        // A PAGE is spoken for by the rule its frame is made by (`mayShow`: installed, or the dock's own two): an app
        // the store lists that the account has not added has nothing carried, whatever frame of it there were.
        serves: (app) => mayShow(app) || app === DOCK_APP,
        // A PAGE IT DOES NOT SPEAK FOR NOW, only because the stack in use is confirmed again, is answered and not left
        // waiting: what-goes.ts `carrying`, by the same word of `serves` and what the dock knows now.
        carrying: (app) => carryingFor(app, mayShow(app) || app === DOCK_APP, knownNow()),
        parted: () => apart !== undefined,
        // THE DOCK'S OWN QUESTIONS go to any app the store lists (the balance, the store itself), to the
        // dock's own plugin, to an auth service on the stack in use (listened to for a change of members,
        // `hearMembers`), to the app the chain names as the one that bills (the fuel), and to four of the
        // network's own, listed or not. WHICH, AND WHY EACH, is asks.ts
        // `dockMayAsk`: the rule is there, with its test; here it is handed what this page knows of the app.
        // (The Hosts registry among the four was found on a live chain, where Hosts was installed and not listed:
        // the question about a host is put only after the registry is read, `askHost`.)
        asks: (app) => apart === undefined && dockMayAsk(app, { listed: isListed(app), dock: app === DOCK_APP, onStack: rolePath.length > 0 && roleAuth.includes(app), bills: app === billed.app }),
        device: onDevice,
        hostState: onHostState,
        // (What the supervisor's frame said that the dock did not take, a question about background transactions on a channel that is not its app's page: said where somebody looking can read it.)
        dropped: (why) => console.warn(`dock: ${why}`),
    });
    // THE DOCK'S HOOKS ask through this one supervisor. (What a plugin tells of by itself - the account paid, its
    // balance moved, a listing changed, an account named another node - comes with what is watched: hooks-live.ts.)
    hooks.connect(carry);
    // (A stack kept from before this page was loaded: the frame is told it, and confirms it or it is left.)
    if (rolePath.length) {
        const as = who;
        const before = rolePath;
        void sayRole().then(() => {
            if (who !== as || rolePath === before) return;
            // (The settings of the account now in use: the person's, where the stack was left (what comes up on OK
            // is worked out by them, `switchLeft`); a role's, where a rung could not be entered, and nothing of an
            // app that role has not stays loaded.)
            if (roleLeft) switchLeft();
            else {
                takeSettings();
                if (listRead()) dropGone();
            }
            draw();
            drawDesktop();
            readRoles();
        });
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
    const at = parse(location.pathname, location.search, location.hash);
    if (at) show(at.app, at.path, false);
    const as = who;
    /** Whether the store was asked for its own list, and whether the rest of the start (below) was done. */
    let storeAsked = false;
    let settled = false;
    const known = () => {
        if (who !== as) return;
        // THE ACCOUNT'S OWN LIST SAYS WHICH APPS ARE ITS OWN (one of its settings: grid.ts). Until its settings file
        // has been read the dock goes by this device's copy of the list, so that a visit after the first is not held
        // up; where this device has none, nothing is known yet, and what the address asked for waits for the reading
        // (`listSaid` comes back here, `listKnown`: when the list is known, and whenever it is another). AN ACCOUNT
        // THAT HAS NO LIST OF ITS OWN HAS THE NETWORK'S STARTING GRID, as the chain answers it (`askStart`), drawn
        // until then as this device kept it. Nothing else stands in for the account's own list. (The store is asked
        // for ITS list, which its own page shows.)
        if (!storeAsked) {
            storeAsked = true;
            readStore();
        }
        if (!list.drawn()) {
            // (THE CHAIN COULD NOT BE ASKED which apps the network starts an account with, and this device kept none
            // to draw: the dock's own page says so, with the press that asks again (`drawDesktop`), and is not left
            // plain. Nothing is concluded: what was kept from before, and a welcome, wait for the answer.)
            if (list.state() === "unasked") welcomeDecided();
            return void drawDesktop();
        }
        takeList();
        // (What waited for the list to be read, `show`: shown now, by the list as it is known now.)
        const waited = listRead() ? pending : undefined;
        if (waited) pending = undefined;
        if (settled) {
            drawDesktop();
            draw();
            return void (waited && (!waited.asker || active === waited.asker) && show(waited.app, waited.path, waited.push, waited.asker, waited.how));
        }
        settled = true;
        appsRead = true;
        // WHAT WAS KEPT FROM BEFORE is held to the list too: an app that is not one of the network's is not kept open.
        // (ONLY AN APP THE DOCK KNOWS IT MAY NOT FRAME, `goesNow`. One it does not know of yet, as every app outside
        // the list is here on a visit after the first, where the accounts service was asked a moment ago, keeps its
        // place until the answer is kept: `settle`. gofractally/psibase#3428.)
        for (const app of goesNow().desk) closed(desk, app);
        save();
        drawDesktop();
        draw();
        const wanted = waited ?? pending;
        pending = undefined;
        if (wanted) show(wanted.app, wanted.path, wanted.push, wanted.asker, wanted.how);
        // A WELCOME: asked for by this address (`/?welcome`), or one this account was in the middle of and the tab
        // is at the dock's own page again. (At an app's address the app is shown: the step itself, or wherever the
        // person went.)
        const asked = who ? welcomeAsked(location.pathname, location.search) : undefined;
        // WHERE THE NEW ACCOUNT WAS GOING before it signed up (desk.ts `nextAsked`): it is taken THERE, with the
        // private part of the link this tab kept for that place (kept-fragment.ts), and the welcome waits for the
        // next time the person is at the dock's own page.
        // (As the sign-up service kept it; for an arrival that carries none, as this tab kept it when it sent the
        // visitor away to sign in.)
        const next = asked && !wanted ? (nextAsked(location.search) ?? nextKept(keptPlaceOf(tabKeeper(), Date.now()))) : undefined;
        const nextPath = next ? `${next.path}${next.key === undefined ? "" : takeFragment(tabKeeper(), next.key, Date.now())}` : "";
        if (asked) history.replaceState(null, "", "/");
        // (Which welcome is kept, waiting or not: desk.ts `arrivalWelcome`. The address names nobody to the dock, so
        // there is no record to read and nothing to wait for.)
        if (asked) {
            desk.welcome = arrivalWelcome(asked, !!next);
            save();
        }
        // (Where it was going first. Else a welcome under way goes on where it was; and one that WAITS is offered at
        // the first page, not where the address is Settings': there Settings is shown and it goes on waiting.
        // desk.ts `waitingWelcomeFires`.)
        if (next) show(next.app, nextPath, true);
        else if (!wanted && location.pathname === "/" && (welcomeUnderWay(desk.welcome) || waitingWelcomeFires(desk.welcome, { settings: !!settingsAt(location.pathname, location.hash) }))) stepWelcome();
        // (Nothing more to wait for: the step is in front by now, or there is none.)
        welcomeDecided();
        watchFigures();
    };
    listKnown = known;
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
        // (The frame says the dock's account: a quiet return made in this tab is settled, and a later one may be made.)
        account.returnSettled();
        returning = false;
        // (The supervisor's frame is this account's: the account's settings file can be read now, and the dock is
        // present at the node's introducer for the apps that may reach the account.)
        if (syncedAt === 0) syncSettings();
        peer.sync();
        if (apart === undefined) return;
        apart = undefined;
        drawDesktop();
        watchFigures();
        return active ? show(active, undefined, false) : draw();
    }
    // (Said already, or being put right.)
    if (apart === user || settling) return;
    const at = active ? { app: active, path: desk.routes[active] } : undefined;
    const asked = who;
    // (This device's supervisor is not the dock's account's: the dock holds no connection as it.)
    peer.reset();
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
        const still = parted(who, device);
        if (still === "agree") return void (at && show(at.app, at.path, false));
        apart = device;
        // (The two have parted: the figures are not asked for while they are, `watchFigures`.)
        stopFigures();
        // NOBODY ON THIS DEVICE, and the node has just confirmed the account (it answered: `now`): the tab goes
        // through the sign-in page by itself, once (desk.ts `comesBack`), and comes back to this place. Where no
        // round is made after all (this browser is not signed in to the network by the supervisor's page), the note.
        if (who && comesBack(still, now !== undefined, account.returnedQuietlyAs(), who) === "by-itself") {
            returning = true;
            draw();
            const as = who;
            void account
                .returnQuietly({ path: placeForRound() })
                .catch(() => false)
                .then((leaving) => {
                    if (leaving || who !== as) return;
                    returning = false;
                    draw();
                });
            return;
        }
        draw();
    });
};

// For a test, and for anybody looking: what the dock has.
(window as unknown as { __home: object }).__home = {
    /** The account signed in; null: nobody is; undefined: the network has not answered yet. */
    get account() {
        return knownWho(answered, who);
    },
    /** The role in use: the accounts of the path (the person first), the account in use, the level. Null: none. */
    get role() {
        const stack = stackFor(knownWho(answered, who), rolePath);
        return who && stack.length ? { path: [who, ...stack.map((step) => step.account)], account: inUse(who, stack), level: levelOf(stack) } : null;
    },
    /** What the vault signed for sends in a role: the account whose keys, how many, of how many needed. */
    get roleSigned() {
        return roleSigned.map((one) => ({ ...one }));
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
    /** The place the dock keeps while the store's page of an app that is not installed is shown; null: none. */
    get carried() {
        return carried ? { app: carried.app, path: carried.path, asker: carried.asker ?? null, how: carried.how ?? null, cut: carried.cut ?? null } : null;
    },
    get routes() {
        return { ...desk.routes };
    },
    /** "<A> opened <B>", the dock's row under the bar (opened.ts): who asked, from where, and the app in front; null: not up. */
    get opened() {
        return openedBy ? { ...openedBy } : null;
    },
    /** Whether it is known yet if a welcome applies to this arrival (desk.ts `WelcomeKnown`). */
    get welcomeKnown() {
        return welcomeKnown;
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
    /** The apps whose page went elsewhere after it had come up: covered (slot.ts). */
    get left() {
        return [...left];
    },
    /** Each slot as the rule has it: why it is covered ("" if shown), how often its frame loaded, whether its word lives, the path the dock started. (Never the word.) */
    get slots() {
        return Object.fromEntries([...slots].map(([app, slot]) => [app, { cover: slot.cover ?? "", loads: slot.loads, worded: slot.word !== undefined, keyed: slot.keys !== undefined, greeted: slot.greeted, path: slot.path }]));
    },
    get others() {
        return {};
    },
    get oneSupervisor() {
        return !!carry;
    },
    /** Whether the account's own list of apps is known (`read`; `list`: what is known of it, grid.ts `ListState`), the dock's apps by that list, and what the store's own page lists. */
    get store() {
        return { on: true, read: listRead(), list: list.state(), apps: apps.map((a) => a.app), listed: (listed ?? []).map((c) => c.account), featured: featured.map((c) => c.account), categories: [...categories] };
    },
    /** Who this device's supervisor says the dock is ("": nobody; undefined: not said), and whether the dock holds its apps back for it. */
    get device() {
        return device;
    },
    get apart() {
        return apart;
    },
    /** What the bar has open ("net", "me"), the account's fuel in percent ("none": the network does not bill), and its balance of the system token as shown. */
    get panel() {
        return panel ?? null;
    },
    get fuel() {
        return fuel === undefined ? null : fuel === "none" ? "none" : fuel.percent;
    },
    /** The app the chain names as the one that bills ("none": it names none; null: its word is not read). */
    get billing() {
        return billed.app === undefined ? null : (billed.app ?? "none");
    },
    get money() {
        return money ?? null;
    },
    /** The account's published keys, an app each, as the supervisor's frame said (null: not said); the app whose row is being removed. */
    get keyRows() {
        return { rows: rows ?? null, busy: rowBusy, said: rowSaid, unread: rowsUnread };
    },
    /** The open apps as the network's panel lists them: those that have a frame, the one most recently in front first. */
    get openApps() {
        return opens.list();
    },
    /** What the dock calls each of the account's apps. */
    get appNames() {
        return Object.fromEntries(apps.map((a) => [a.app, a.name]));
    },
    /** The account's settings as this page has them, and whether they are the account's file's (`synced`) or have a change the file lacks. */
    get settings() {
        return { synced, unwritten: settings?.unwritten ?? false, remote: settings?.remote ?? false, values: settings?.get() ?? null };
    },
    /** The home screen: how many times a layout was handed to be kept since this page was loaded (each is one change of the settings, `settings`). */
    get launcher() {
        return { kept: launcherKept };
    },
    /** The account's fuel as the billing app's plugin answers it now, live (whole numbers of the billing token's smallest unit): for a walk that measures what a write costs. Null: no supervisor yet, or the chain names no app that bills, or its word could not be read. */
    fuelNow: () => (carry ? billed.read().then((app) => (app ? asked(hooks.fuel(app)) : null)) : Promise.resolve(null)),
    /** The introducer: what is held for apps that are not open, which apps may reach the account while closed, and what the account's connection has cost so far. */
    get peer() {
        return { held: peer.held(), reach: apps.map((a) => a.app).filter((app) => mayReachClosed(settingsNow(), app)), seen: peer.seen(), cost: peer.cost() ?? null };
    },
    /** The settings file read again now (as coming back to the page does). */
    syncSettings: () => syncSettings(),
    /** The settings file's bytes as the account's files keep them (hex: the vault's sealed bytes, nothing readable), or null: for a walk on a node that answers no reader without a session. */
    settingsFile: () => (carry ? asked(hooks.settingsFile).then((bytes) => bytes && toHex(bytes).toUpperCase()) : Promise.resolve(null)),
    /** How the account chose things to look ("dark", "auto", "light"), and the scheme that comes to on this device. */
    get appearance() {
        return preferences.current.appearance;
    },
    get scheme() {
        return preferences.scheme;
    },
    /** The welcome the account is in the middle of: the step it stands at (and its page), and whether it waits; null: none. */
    get welcome() {
        return desk.welcome ? { ...desk.welcome, step: welcomeStep() ?? null } : null;
    },
    /** An approval that was not asked for because the app is not installed, as the dock's bar says it; null: none. */
    get refused() {
        return refused ? { ...refused } : null;
    },
    /** The app the dock's bar offers to block (it asked again at once), or null. */
    /** Which apps the account has blocked from asking, as the dock holds it now (the setting without what was dropped here). */
    get asks() {
        return asksNow() ?? {};
    },
    get offer() {
        return offer ? { ...offer } : null;
    },
    get asking() {
        return asking ? { app: asking.app, request: asking.request, asker: asking.askerApp } : null;
    },
    get outside() {
        return outside ? { app: outside.app, origin: outside.origin } : wanted ? { app: wanted.app, origin: wanted.origin, waiting: true } : null;
    },
};

// ---------------------------------------------------------------------
// THIS LOAD'S CHAIN ID, AND THE START. What the dock keeps is filed by network (by-network.ts): the node is asked
// its chain id beside each asking of who is signed in, and THE DOCK STARTS AS NOBODY AND AS NO ACCOUNT BEFORE THAT
// ASKING'S OUTCOME IS IN. With the id, what this device kept on this network is read first (`filedBy`). Without it
// (the request failed, or the answer was no id) this load reads nothing that was kept and keeps nothing.
const network = chainAsker(askNode((input, init) => fetch(input, init)));
/** The id's outcome is in (undefined: not had): told once for a load, before the dock starts as anybody (`gate`). */
const filedBy = (id: string | undefined) => {
    kept.took(id);
    // (The network's own name and logo: a record of another chain, or of none, is dropped and the bar drawn again. brand.ts.)
    brand.network(id);
    stored = read(kept.local.getItem(STORE_KEY));
    icons = readIcons(kept.local.getItem(ICONS_KEY));
    startHere = startKept.read();
    // (The installed app starts where it was put away ON THIS NETWORK: put on the address before `start` reads it. pwa.ts.)
    pwa.filed();
};
/** Who the node says is signed in goes to `start` through this: held until the id's outcome is in (by-network.ts `startGate`). */
const gate = startGate(network, {
    filed: filedBy,
    start: (now) => {
        start(now);
        // (The accounts to switch among became known, or changed: the panel that lists them is drawn again.)
        drawPanels();
    },
});

draw();
account.on("change", (now) => gate.said(now));
// (No answer: nothing is concluded, the node is asked again, and after a few seconds the dock's page says so. reach.ts.)
askUntilAnswered(
    { first: network.beside(account.ready), again: () => network.beside(account.refresh()) },
    {
        answer: (answer) => {
            gate.answered(answer);
            // Nobody is signed in to the dock, and the browser is signed in to the network: entered with no question.
            if (answer === null && who === null) account.enterQuietly();
        },
        late: (is) => {
            $("unreached").hidden = !is;
            $("unreached").textContent = is ? unreachedWords(networkLabel()) : "";
        },
    },
);
