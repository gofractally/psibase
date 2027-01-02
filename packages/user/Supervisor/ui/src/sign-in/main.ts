// The network's front door. An app host sends a visitor here when the node
// does not know who they are; the visitor signs in with a passkey and is
// returned to the page they asked for as one of their accounts. Nobody
// goes on to an app without an account.
//
// This page runs on the supervisor origin, which holds sessions and the
// accounts this browser lists. The passkey is the vault's (gofractally/
// psibase#2334, section 8): it is made for the vault's host and used only
// on the vault's origin, and its secret, the root derived from it, the
// guest key and every owner key never come to this page. This page holds a
// handle for what a passkey unlocked and asks the vault for public keys
// and signatures (passkey.ts), and is handed one private key, the
// account's active key, for the supervisor's key store.
import { type SignupProvider, type StatusAnswer, answerOf, newHereOf } from "./new-here";
import { RELOGIN_STATE, noteTakeover, reloginParams, takeReloginNote, takeTakeover } from "./switch-sent";
import { type Arrival, arrivedAt, forgetArrivals, settleArrivals } from "../arrived-list";
import { signInOrRefuse } from "../host/one-host";
import { DOCK_APP, SUPERVISOR_APP } from "../host/origin";
import { dropHostSession } from "../host/sign-out";
import { endLeft, endOwn, noteLeftByPress, takeUpLeft } from "../left-list";
import { type LeaveAt, isPersons, leavePress, notDoneWords, signOutWords } from "./leave-press";
import { type HandOver, keepForVaultReturn, leaveBy, submitting } from "./last-step";
import { visitorFirst } from "./visitor-first";
import {
    type GuestSession,
    clearGuestSession,
    loadGuestSession,
    rootHost,
    saveGuestSession,
} from "../guest-session";
import {
    ANY_NAME_RULE,
    NAME_RULE,
    type PageContext,
    SAY_ONCE_KEY,
    type View,
} from "./context";
import { forgetHostSession } from "../host/storage-keys";
import { networkOfLoad, openingNotice } from "./network-record";
import { ownPasskeyOfName } from "./not-opened";
import {
    type HandoverRequest,
    type KeyRecord,
    offersHandover,
    NOT_FROM_ADMIN,
    REQUEST as HANDOVER_REQUEST,
    forgetRequest,
    handoverWords,
    isMaking,
    isPending,
    keepRequest,
    keptRequest,
    mentionsHandover,
    noteMaking,
    readHandoverRequest,
} from "./handover-request";
import { arrivedFrom } from "./arrived-from";
import { nodeOwnAnswers, readDestination, resolveAppOrigin, siblingOrigin, signedOutAt, takeRecorded, takeServed } from "./destination";
import { endOutcomeFor, keepOutcome, keepWords, madeKept, outcomeOf, takeActivationNote, takeNote } from "../enroll-note";
import { enrollNamed, enrollStep } from "./enroll-round";
import { activateNamed, activateStep, finishingWords, passkeyNeededWords } from "./activate-round";
import { pushActivation } from "./activation-tx";
import { sessionAccepted } from "./session-probe";
import { NOT_AN_APP_PRESS, notAnAppWords, refusedName } from "./node-own";
import { logInLink, logInWords } from "./login-link";
import { enterParams, enteringAgain, fromEnteringPage, lastStep, owesLogin, readReturn, refusedReturn, requestOnReturn, returnsTo, vaultPageAddress, viaEnteringPage } from "./enter";
import { clearFast } from "./fast-switch";
import { nobodyInFront } from "./front";
import { DOCK_ORIGIN, fromDock, inDock, keysNotHere, keysOpened, leave, showView } from "./in-dock";
import { keysFacts } from "./keys-here";
import { takeKeyMissing, takeVaultLocked } from "../vault-locked";
import { type KeyNow, type KeyRound, isDockRound, keyRound, noKeyWords, passkeyOpened, refreshed, retry, whyOf } from "./key-again";
import { QUIET_KEY, isQuietRound } from "./quiet";
import { type Login, type QuietEntry, afterFailedEntry, forWantOfKey, goesOnUnlessReplaced, goesStraightBack, leavesNote, passingWords, takesLoginBack, tellsVault } from "./quiet-entry";
import { keyKeptNow, noteTryAgain, pressedAddress, pressedLogIn, refusedWords, renewedLogIn, replacedWords, takeTryAgain, tryAgainKey } from "./once-more";
import { causeOf, forgetNotes, noteRound, notesFor, settleArrival, takeNotes } from "./arrival-does";
import { arrivalShows, arrivalWaits, keyStandsWords, keyStayed, namedBesideListed, retryAtStart } from "./key-stands";
import { type Stayed, notSignedOutWords, signOutAll } from "./remove-here";
import type { GuestSigner } from "./signup";
import {
    NETWORK_KEY,
    type Network,
    accountFor,
    appsEnteredAs,
    carryPasskey,
    choiceFor,
    chooseWayFor,
    claimByName,
    clearDevice,
    credentialFor,
    dropPendingName,
    dropFromDevice,
    enteredAppAs,
    enteredHereAs,
    fetchRecord,
    heldAccounts,
    keptKeyOf,
    keyForgets,
    keyStandsAccounts,
    logoutFor,
    markKeyStands,
    markSignedOut,
    openedHereBy,
    rememberChoice,
    removeDoors,
    setCurrent,
    settleWayFor,
    signedOutAccounts,
    signedOutHere,
    signsInHere,
    loadDevice,
    loginFor,
    loginProvingKey,
    tokenFor,
    vaultStepSentOn,
    wayBackHere,
    withWayFor,
} from "./device";
import { noPasskeyNotice, sendingWords } from "./no-passkey";
import { notItsKeyNotice } from "./not-its-key";
import { HAS_PASSKEY_KEY, notePasskeyUsed } from "./passkey-hint";
import {
    Cancelled,
    type Carried,
    type PasskeyLabel,
    type Resume,
    type Returned,
    Unsupported,
    type Unlocked,
    accountKeys,
    accountOfUserId,
    canDiscardPasskey,
    lastHandle,
    unlockedByHandle,
    vaultKeepsKey,
    vaultSharesStorage,
    canLookUpSilently,
    fetchChainId,
    discardPasskey,
    fromB64Url,
    makePasskey,
    chooseOtherWay,
    otherWayChosen,
    takeReturn,
    warmForLogIn,
    readPasskey,
    personChose,
    tellVaultEntered,
    vaultHoldsRequestFor,
    vaultEnterAs,
    vaultKeyDrop,
    vaultKeyFinish,
    vaultKeyRequest,
} from "./passkey";

// ---------------------------------------------------------------- helpers

const $ = <T extends HTMLElement>(id: string) =>
    document.getElementById(id) as T;

const root = rootHost();
const rootName = root.replace(/:\d+$/, "");

// ------------------------------------------------------------ destination

// The app and path come from the URL, and are checked (destination.ts).
const query = new URLSearchParams(window.location.search);

// A REQUEST FROM THE NODE'S ADMIN PAGE for this passkey's public keys for an account (handover-request.ts):
// `handover`, `return`, `state`. It is read once, here, and taken out of the address at once, so that a reload, a
// copied link and whatever this page does next (a provider's sign-in also comes back with a `state`) never see it.
// One that is not whole and exactly as that file says is dropped the same way, and the page is its ordinary self.
//
// What a request that is taken leads to is in `start`: the Recover step (account.ts) for that account, which the
// node must first say its admin page asked for. A request that is not taken is said in one line on the page's
// ordinary first screen.
let handoverArrived: { request?: HandoverRequest } | undefined;
/** A request arrived and was not taken: said, once, on whichever of this page's own screens the visit ends on. */
let handoverRefused = false;
if (mentionsHandover(query)) {
    const request = window.top === window ? readHandoverRequest(query, window.location.protocol, rootHost()) : undefined;
    for (const name of Object.values(HANDOVER_REQUEST)) query.delete(name);
    const rest = query.toString();
    window.history.replaceState(window.history.state, "", `${window.location.pathname}${rest ? `?${rest}` : ""}`);
    forgetRequest(window.sessionStorage);
    handoverArrived = { ...(request ? { request } : {}) };
}

const destination = readDestination(query);

// The host the app's pages are at, which is the name the visitor sees: set
// with `destination.app` once `start` has asked which host serves the app.
// (In a tab back from the vault's own page `destination.app` is first the
// name that tab's record of the round has: `resumeHandOver`.)
let servedAt = destination.app;

// "step=account": choose, create or recover an account.
// "step=manage": the accounts on this browser and their owner-key actions.
// (Not constant: the page can go on to its account step where it stands, see `toAccountStep`.)
let step = query.get("step");
let accountStep = step === "account" || step === "manage";

const go: PageContext["go"] = (next, extra = {}) => {
    const params = new URLSearchParams({
        step: next,
        ...(destination.explicit ? { app: destination.app, path: destination.path, ...enterParams() } : {}),
        ...extra,
    });
    // (This page's word that it names the account itself: switch-sent.ts `noteTakeover`.)
    const intent = params.get("intent");
    const named = params.get("account");
    if (next === "account" && (intent === "recover" || intent === "import") && named) noteTakeover(params.get("app") ?? "", intent, named);
    // In place of this page: the sign-in page's steps are one entry in the tab's history, which
    // the app takes the place of at the end. A step that added an entry stayed behind the app,
    // and Back from the app landed on it, in the middle of a round that was over.
    // (From the dock's frame: the tab goes there. No step but `manage` is shown in a frame: in-dock.ts.)
    leave(`${window.location.pathname}?${params}`, true);
};

// ------------------------------------------------------------------ views

const views: View[] = [
    "welcome",
    "account",
    "manage",
    "working",
    "done",
    "refused",
    "unsupported",
    "leave",
    "handover",
];

// (IN THE DOCK'S FRAME only the manage step's own views are ever drawn; for any other, the first form among them,
// nothing is drawn and the dock is told, which takes the tab to this page's own keys: in-dock.ts `showView`.)
const show = (view: View) => showView(view, views, (v, hidden) => void ($(`view-${v}`).hidden = hidden), inDock, keysNotHere);

const working = (title: string, detail = "") => {
    $("working-title").textContent = title;
    $("working-detail").textContent = detail;
    show("working");
};

const setNotice = (message?: string) => {
    const el = $("notice");
    el.hidden = !message;
    el.textContent = message ?? "";
};

const setButton = (label: string) => {
    $("btn-create-label").textContent = label;
};

/** The line under the button: a sentence and, optionally, one link. */
type BelowLink = { label: string; run: () => void };

const setBelow = (text?: string, ...links: (BelowLink | undefined)[]) => {
    const el = $("below");
    el.textContent = text ?? "";
    const shown = links.filter((l): l is BelowLink => !!l);
    el.hidden = !text && !shown.length;
    shown.forEach((link, i) => {
        el.append(i ? " · " : text ? " " : "");
        const a = document.createElement("button");
        a.type = "button";
        a.className = "si-link";
        a.textContent = link.label;
        a.addEventListener("click", link.run);
        el.append(a);
    });
};

// (`HAS_PASSKEY_KEY`, which passkey this browser last used: passkey-hint.ts, which also says what is never noted as one.)

// An earlier version of this page kept the holder's name here across a
// sign-out. Nothing writes it now; it is removed wherever it is found.
const WHO_KEY = "psibase.passkey-holder.v1";

interface Holder {
    /** The account (or the name picked for one) this app would be entered as. */
    name?: string;
    displayName?: string;
}

// Who this browser's remembered passkey belongs to, from what the browser
// holds for a session that lapsed without a sign-out.
const currentHolder = (): Holder => {
    const device = loadDevice();
    // The account this app knows, or the only account there is. With
    // several and no choice yet, no one account stands for the holder.
    const held = heldAccounts();
    const name = choiceFor(destination.app) || (held.length === 1 ? held[0] : undefined);
    return { name, displayName: device.displayName };
};

// What the first screen may say about who is here. Browser storage is not
// evidence: it outlives a chain that was started again and accounts that no
// longer exist. So nothing from it is shown or filled in until the chain
// has confirmed it (gofractally/psibase#2316), and this stays empty until
// `verifyRemembered` has done that.
let verifiedHolder: Holder = {};

const forgetPasskeyHint = () => {
    window.localStorage.removeItem(HAS_PASSKEY_KEY);
    window.localStorage.removeItem(WHO_KEY);
};

// The first screen logs in, and only that: its button only ever says
// "Log in". An account is made through a sign-in provider, with the
// buttons under it (signup.ts), whoever the visitor is. This page does not
// make an account from an account the visitor already has.
//
// "LOG IN TO ANOTHER ACCOUNT" (`step=account&intent=login`, from the
// accounts' own button): the same form and the same `signIn`, for an
// account that exists and that this browser does not list. Its name is
// typed and its passkey signs in. Nothing is created from that screen: a
// name that is not an account greys the button out and is said to be none,
// as for a stranger, and the ways to make an account are the accounts' two
// other buttons.
// (With `name=<account>` the form comes with that name in it, and "Log in" is the one press: login-link.ts. The
// name is the only thing taken from the address, and nothing is asked of the passkey before the press.)
const logIn = logInLink(query);
const logInScreen = logIn.screen;
const LOG_IN = "Log in";
/** What is said of a name that is no account, where one cannot be made from it. */
const noSuchAccount = async (name: string) => {
    if (logInScreen) return `There is no account called ${name}. Check the spelling.`;
    const providers = await signupProviders();
    return (
        `There is no account called ${name}. ` +
        (providers.length
            ? `New here? Use ${providers.length === 1 ? `"${providerButtonLabel(providers[0])}"` : "one of the buttons"} below to make an account.`
            : "Check the spelling.")
    );
};
let labelSeq = 0;
let labelTimer: number | undefined;

/**
 * A password manager may fill the name field with what an earlier version
 * of this page labelled a passkey: the account name and a count of further
 * accounts ("name +2"). Only the name is meant.
 */
const cleanName = (typed: string) =>
    typed
        .trim()
        .toLowerCase()
        .replace(/^@/, "")
        .replace(/\s+\+\d+$/, "");

/**
 * The first screen's button follows the name in the field.
 *
 * Logging in is for an account that exists: the button is greyed out
 * until the name typed is one, and a name that is not is said to be none,
 * with the way to make an account. (If the network cannot be asked, the
 * button is left usable.)
 */
/** The name the button was last settled for. */
let labelled: string | undefined;
const labelButtonForName = async (delay = 0) => {
    const button = $<HTMLButtonElement>("btn-create");
    const name = cleanName($<HTMLInputElement>("start-name").value);
    // Asked about this very name already, and nothing else since: the
    // button stays as it is. (Leaving the field to press the button says
    // "changed" once more; greying the button out for a moment then would
    // swallow the press.)
    if (labelled === name) return;
    labelled = undefined;
    const seq = ++labelSeq;
    window.clearTimeout(labelTimer);
    setButton(LOG_IN);
    // Not known yet whether it is an account.
    button.disabled = true;
    if (!ANY_NAME_RULE.test(name)) return;
    await new Promise((r) => (labelTimer = window.setTimeout(r, delay)));
    if (seq !== labelSeq) return;
    let missing = false;
    try {
        missing = !(await lookUpName(name)).exists;
    } catch {
        // Not known; the button is usable.
    }
    if (seq !== labelSeq || $("view-welcome").hidden) return;
    button.disabled = missing;
    labelled = name;
    if (missing) {
        const said = await noSuchAccount(name);
        if (seq !== labelSeq || $("view-welcome").hidden) return;
        setNotice(said);
    } else if (/^There is no account called /.test($("notice").textContent ?? "")) {
        setNotice();
    }
};

// ------------------------------------------------- "New here?": signing up

/**
 * THIS NODE'S HOST, as a person knows it: what the words under "New here?" call the host. Never the sign-up service's
 * own address on it ("x-signup.…"), which is plumbing. It is also the only name this page has for the network: a
 * visitor is nobody yet, and the network's name is not a visitor's to ask.
 */
const signupHost = rootName;
/** What the sign-up service answered at `/status` (new-here.ts); undefined: not answered yet. */
let signupAnswer: StatusAnswer | undefined;
let signupAsked: Promise<StatusAnswer> | undefined;
const askSignup = () =>
    (signupAsked ??= answerOf(fetch(`${siblingOrigin("x-signup")}/status`)).then((answer) => {
        signupAnswer = answer;
        return answer;
    }));
/** The ways a first account can be made here; none where this host is not making accounts, or could not be asked. */
const signupProviders = async (): Promise<SignupProvider[]> => {
    const shown = newHereOf(await askSignup(), signupHost, rootName);
    return shown.is === "offered" ? shown.providers : [];
};

// The development provider keeps its own label; it is no identity check.
const providerButtonLabel = (provider: SignupProvider) => provider.label;

/**
 * "Create an account": to the node's sign-up service, whose pages take it from there (the ways it
 * offers, the name) and send the visitor to the vault's own page, which makes the account and goes
 * to the app (gofractally/psibase#2390). This page is not come back to.
 *
 * The vault's page seals the app's keys to the one-time key that the vault's frame under the app's
 * entering page left with the node. Where it was not that entering page that sent the visitor here
 * (the accounts, an app's own button: they come with a request the vault's frame under the app's own
 * page made, which was seen NOT to be with the node when the vault's page asked for it), the visitor
 * goes by the entering page, so that the key is there: it sends them on to the sign-up service
 * (`signup=1`).
 */
const startSignup = async (_provider: SignupProvider, _beside: boolean) => {
    working("One moment");
    const to = new URLSearchParams({ app: servedAt, path: destination.path });
    // WHERE THE VISITOR WAS GOING (gofractally/psibase#2532): the app and the page in it, as one value. The sign-up
    // service keeps it with the sign-up and the new account's arrival at Home carries it; Home opens it after its
    // welcome. (A visitor who was sent here from nowhere was going nowhere.)
    if (destination.explicit) to.set("next", `${servedAt}${destination.path}`);
    // (`via=enter` is a word in an address, which anyone can write: it is believed only where the one-time key IS
    // with the node for the app. Otherwise the visitor goes by the entering page, ONCE: that page sends them on to
    // the sign-up service and never back here, so no address can make a round that does not end.)
    const direct = !destination.explicit || window.top !== window || (viaEnteringPage() && (await vaultHoldsRequestFor(servedAt)));
    // (In place of this page, as every hop of the round.)
    window.location.replace(
        direct ? `${siblingOrigin("x-signup")}/?${to}` : `${await resolveAppOrigin(destination.app)}/common/enter?${new URLSearchParams({ path: destination.path, signup: "1" })}`,
    );
    return new Promise<void>(() => undefined);
};

/**
 * Under "New here?" (new-here.ts): the way to make an account, where this node's sign-up service is making them; one
 * sentence where it is not; that it could not be asked, with a way to ask again; and nothing until it answered.
 */
const renderProviders = () => {
    const section = $("start-new");
    const list = $("start-providers");
    const said = $("start-said");
    const again = $("start-again");
    // (Nor on "Log in to another account": that screen makes no account.)
    if (logInScreen) return void (section.hidden = true);
    const draw = () => {
        const shown = newHereOf(signupAnswer, signupHost, rootName);
        section.dataset.state = shown.is;
        section.hidden = shown.is === "asking";
        list.textContent = "";
        said.textContent = shown.is === "closed" || shown.is === "unasked" ? shown.words : "";
        said.hidden = said.textContent === "";
        // (The press that asks again is not among the ways to make an account: it has a place of its own.)
        again.textContent = "";
        const press = (to: HTMLElement, label: string, name: string, act: () => void) => {
            const button = document.createElement("button");
            button.type = "button";
            button.className = "si-btn si-provider";
            button.dataset.provider = name;
            button.textContent = label;
            button.addEventListener("click", act);
            to.append(button);
        };
        if (shown.is === "offered")
            for (const provider of shown.providers)
                press(list, providerButtonLabel(provider), provider.name, () => {
                    setNotice();
                    void startSignup(provider, false).catch((e) => {
                        renderWelcome();
                        setNotice(describeFailure(e));
                    });
                });
        if (shown.is === "unasked")
            press(again, shown.again, "again", () => {
                signupAnswer = undefined;
                signupAsked = undefined;
                renderProviders();
            });
    };
    draw();
    if (signupAnswer === undefined) void askSignup().then(draw);
};

const renderWelcome = () => {
    $("network").textContent = rootName;
    document.title = `Welcome · ${rootName}`;

    const knownPasskey = !!window.localStorage.getItem(HAS_PASSKEY_KEY);
    const holder = knownPasskey ? verifiedHolder : {};
    const greeting = holder.displayName ?? holder.name;
    $("headline").textContent = greeting ? `Welcome back, ${greeting}` : "Log in";
    $("lede").textContent = "Enter your username, and your passkey signs you in.";
    renderProviders();
    const name = $<HTMLInputElement>("start-name");
    if (!logInScreen && !name.value && holder.name) name.value = holder.name;
    if (logIn.name && !name.value) name.value = logIn.name;
    setButton(LOG_IN);
    void labelButtonForName();
    if (accountStep) {
        // Asked to connect an account without being signed in: the passkey
        // comes first, and the older account-and-key prompt stays one
        // click away.
        setBelow("Have an account with a key of its own?", {
            label: "Use it instead",
            run: () =>
                window.location.assign(
                    `/prompt.html?classic=1&returnPath=${encodeURIComponent(destination.path)}`,
                ),
        });
    } else if (knownPasskey && greeting) {
        // Someone else at this browser, or another of the visitor's
        // accounts: each has its own passkey, found by its name.
        setBelow(`Not ${greeting}?`, {
            label: "Use a different account",
            run: () => {
                forgetPasskeyHint();
                $<HTMLInputElement>("start-name").value = "";
                renderWelcome();
            },
        });
    } else {
        setBelow("");
    }
    if (logInScreen) {
        const words = logInWords(logIn.name, !!loadGuestSession());
        $("headline").textContent = words.headline;
        $("lede").textContent = words.lede;
        // (To the accounts: the step before this one is not an entry of its own to go back to. Sent here for one
        // account and signed in to nothing: there are no accounts to go back to, and "Log in" is the one button.)
        if (words.back) setBelow("", { label: "Back", run: () => go("account") });
        else setBelow("");
    }

    if (destination.explicit) {
        $("dest-avatar").textContent = destination.app[0].toUpperCase();
        const host = $("dest-host");
        host.textContent = "";
        host.append(destination.app);
        const dim = document.createElement("span");
        dim.className = "si-dim";
        dim.textContent = "." + rootName;
        host.append(dim);
        $("destination").hidden = false;
    }
    show("welcome");
};

/** What the page says where the node no longer honours the guest session it holds. */
const SESSION_ENDED = "Your earlier sign-in is no longer valid here. Use your passkey to continue.";

/**
 * THE PAGE'S WAY FOR A GUEST SESSION THAT HAS ENDED: the session is dropped, and the first screen says why (`said`),
 * with the passkey as the way on. One way, for a tab that came straight back from an app where the node, asked,
 * no longer honours this page's session (`begin`), and for the post that tells the node of the visitor where the
 * route's answer says the same of it or the token has no time left to post (visitor-first.ts).
 */
const sessionEnded = (said: string) => {
    clearGuestSession();
    renderWelcome();
    setNotice(said);
};

// ------------------------------------------------------------------ node

interface GuestLoginReply {
    access_token: string;
    guest: string;
    exp: number;
}

/**
 * Logs a guest key in to the node. Whose key it is does not matter to the
 * node: a passkey's guest key (signed in the vault), or the key a sign-up
 * makes for itself before there is a passkey (signup.ts).
 */
const guestLoginWith = async (signer: GuestSigner): Promise<GuestLoginReply> => {
    const exp = Math.floor(Date.now() / 1000) + 60;
    const proof = await signer.sign(`psibase guest login\n${rootName}\n${exp}`);
    const res = await fetch(`${siblingOrigin("transact")}/guest-login`, {
        method: "POST",
        headers: {
            "Content-Type": "application/json",
            Accept: "application/json",
        },
        body: JSON.stringify({ key: signer.publicKey, exp, sig: proof }),
    });
    if (!res.ok) {
        throw new Error("The network did not accept the sign-in. Try again.");
    }
    return (await res.json()) as GuestLoginReply;
};

/** The passkey's own session: its guest key signs the login, in the vault. */
const guestLogin = async (unlocked: Unlocked): Promise<GuestSession> => {
    const reply = await guestLoginWith(unlocked.guest);
    return {
        token: reply.access_token,
        guest: reply.guest,
        exp: reply.exp,
        publicKey: unlocked.guest.publicKey,
        credentialId: unlocked.credentialId,
    };
};

// The apps this browser was given a session for, so signing out can take
// those sessions back.
const APPS_KEY = "psibase.guest-apps.v1";

const rememberApp = (app: string) => {
    const apps = new Set<string>(
        JSON.parse(window.localStorage.getItem(APPS_KEY) ?? "[]"),
    );
    apps.add(app);
    window.localStorage.setItem(APPS_KEY, JSON.stringify([...apps]));
};

/**
 * Ends the session everywhere this browser holds it, and drops its keys. WHERE ACCOUNTS STAYED THEY ARE THE ANSWER
 * (remove-here.ts `signOutAll`): an account whose key the vault did not forget, or that the plugins could not sign out
 * of one of its apps, is still on this browser's list, and then NOTHING OF THE PAGE'S OWN IS CLEARED: the page is still
 * signed in, says who stayed, and the same press is there to do it again. No answer: this browser is signed out.
 */
const signOutEverywhere = async () => {
    const apps: unknown = JSON.parse(window.localStorage.getItem(APPS_KEY) ?? "[]");
    // Each app drops its own session, and with it the network-wide
    // identity that usage is counted under. The destination is included so
    // that identity goes even if no app was entered from this page.
    // (One of the node's own services that is in the list is ended as any other: destination.ts `signedOutAt`.)
    const hosts = signedOutAt(apps, destination.app);
    await Promise.allSettled(
        hosts.map(async (app) =>
            fetch(`${await resolveAppOrigin(app)}/common/end-session`, {
                method: "POST",
                credentials: "include",
            }),
        ),
    );
    // The active keys leave the supervisor's key store too; the passkey
    // brings them back at the next sign-in. For each account: whatever key
    // the vault kept for it FIRST (the plugins forget the key the chain has
    // now, and the vault's may be an older one), then the plugins' part; an
    // account leaves this browser's list only where both were done.
    // (The vault is asked through the page's one place for it, device.ts `keyForgets`: an account the vault says it
    // forgot is no longer named as one whose key stands; gofractally/psibase#3400.)
    const listed = loadDevice().accounts.map((account) => account.name);
    const named = keyStandsAccounts();
    const stayed: Stayed[] = await signOutAll(listed, { ...removeDoors, forgetKey: keyForgets.forget });
    // AND THE ACCOUNTS NAMED AS ONES WHOSE KEY THE VAULT DID NOT SAY IT FORGOT THAT THIS BROWSER NO LONGER LISTS
    // (key-stands.ts `namedBesideListed`): the vault is asked for each of them too. One whose key still stands
    // stayed, as a listed account whose key stands did, and is said with them.
    stayed.push(...keyStayed(await keyForgets.askAll(namedBesideListed(named, listed))));
    // NOT SIGNED OUT YET: who stayed is the answer, and nothing below is done (the page's own records and its session stay).
    if (stayed.length) return stayed;
    window.localStorage.removeItem(APPS_KEY);
    // Nor which apps switch account without asking: that was this visitor's word.
    clearFast();
    // Nothing is kept that says who was here: not the name, and not which
    // passkey they used. The next visitor is a stranger, and a new name
    // typed here gets a passkey of its own.
    forgetPasskeyHint();
    clearDevice();
    clearGuestSession();
    // Nor a note of an account that arrived a moment ago and no sign-in page has taken up yet (arrived-list.ts): the
    // next sign-in page would list it again.
    forgetArrivals();
    // Nor is the account in front any more, for any page of the network on this device (front.ts).
    await nobodyInFront().catch((e) => console.warn(e));
    // The host of client plugins forgets its own records of who was here.
    // WHAT THE APPS SAVED ON THIS DEVICE STAYS (contacts, approvals: the
    // plugins' tables, filed under the account's name): signing out removes
    // keys, and erasing is the person's own act, "Erase what this browser
    // kept" in Home's settings, which the supervisor's host frame under Home
    // does (host/erase-dock.ts). NO SIGN-IN PAGE ERASES IT, at the top or in
    // a frame: a page of its own may be given storage of its own by the
    // browser, and would erase a copy.
    await forgetHostSession();
};

/**
 * Hands the session to the destination app and goes there.
 *
 * This is a top-level form post, not a background request: the app's host
 * sets its own cookie as the page the visitor is navigating to, which every
 * browser keeps, and then sends the visitor on to the page that was asked
 * for. The token travels in the request body, never in a URL.
 *
 * `visitorOnly`: the app already holds an account's session, so only the
 * network-wide identity that usage is counted under is set, and the app's
 * own session is left as it is.
 *
 * `entry`: what kind of round this is and what became of the app's login in
 * it (quiet-entry.ts), for the visit to the vault's own page and the way
 * back from it. `owed`: the login could not be made for want of the key and
 * is made when the visitor is back from the vault's page (enter.ts
 * `owesLogin`), with the key that page hands the vault's frame here for
 * `signer`, that frame's request.
 */
const submitSession = async (
    session: GuestSession,
    visitorOnly = false,
    account?: string,
    entry?: { round: QuietEntry; login: Login; owed?: { signer: string } },
) => {
    // THROUGH THE VAULT'S OWN PAGE FIRST, in a browser where the vault's
    // frame in this page does not see the vault's own storage (it keeps a
    // framed origin's storage apart per site: gofractally/psibase#2376).
    // There the account's vault and signing key are put in the vault's own
    // storage if they are not there, and the app's pages are given their
    // keys: a grant, sealed to the vault's frame in the app's entering page
    // (`enter`, passed on as it came). The visitor comes back here with
    // `vg=1` and the sealed grant in the address fragment, and the session
    // is handed over then (`resumeHandOver`). Where storage is shared,
    // nothing of this happens. Nor where the app's pages hold the
    // account's keys already: see below.
    // (Not where this page is itself in a frame, as under Supervisor's prompt
    // page, which frames the app that asks: the vault's own page refuses to
    // be framed, and nothing can be approved in a frame. The app in the
    // frame is entered with no key placed.)
    if (account && window.top === window && !(await vaultSharesStorage())) {
        // WITHOUT A REQUEST of the vault's frame under the app (this page
        // was not opened from the app's entering page, or the request was
        // lost on the way: a provider's page sends the visitor back to an
        // address of its own making), the app's pages cannot be given their
        // keys. The request is not kept anywhere to be found again; the
        // visitor is sent to the app's entering page, which makes a new one
        // and sends them back here with it, signed in by then, and this is
        // reached again. Once: if that was done a moment ago and there is
        // still no request, the frame there cannot make one, and the app is
        // entered without (it works as far as it can without keys).
        const TRIED_KEY = `psibase.sign-in.entering.${destination.app}`;
        if (!fromEnteringPage() && destination.explicit) {
            if (!(Date.now() - Number(window.sessionStorage.getItem(TRIED_KEY) ?? 0) < 60_000)) {
                window.sessionStorage.setItem(TRIED_KEY, String(Date.now()));
                window.sessionStorage.removeItem(BOUNCE_KEY);
                window.location.replace(`${await resolveAppOrigin(destination.app)}/common/enter?${new URLSearchParams({ path: destination.path })}`);
                return new Promise<void>(() => undefined);
            }
        } else {
            window.sessionStorage.removeItem(TRIED_KEY);
        }
        // THE APP'S PAGES HAVE THE ACCOUNT'S KEYS ALREADY (the app was
        // entered as it before in this browser, and that still stands):
        // nothing is to be fetched, so the vault's own page is not visited
        // and asks nothing. The vault's frame under the app's pages has
        // only to be told who the app is entered as now, and it believes
        // nobody on the way: the vault's frame HERE signs a statement of it
        // with the account's own key, for that frame's one request, and the
        // statement goes where a sealed grant goes, in the fragment of the
        // last step's address (Vault enter/statement.ts). Not on a second
        // round: its request names nothing held, and it goes by the vault's
        // page. If that frame does not believe the statement, the entering
        // page sends the visitor round once more, and that round is one.
        // (Nor where the app's login is owed: the frame here has no key to sign a statement with.)
        const request = query.get("enter");
        if (request && fromEnteringPage() && !enteringAgain() && !entry?.owed) {
            const statement = await vaultEnterAs(destination.app, account, request);
            if (statement) {
                await postSession(session, visitorOnly, statement);
                return;
            }
        }
        // THE NODE IS TOLD OF THE VISITOR FIRST (visitor-first.ts): the vault's own page reads the chain when it
        // stands, and the node answers that read for a browser it knows. The rule there owns the order: its one
        // post to this page's own host, and only when that is answered 200 what is kept for the way back, what the
        // vault is told, and the tab's leaving. This hands it the page's doings and decides nothing. Where the post
        // is not taken the rule says so on the page's one-sentence screen and waits for its "Try again"; where the
        // route's answer says that this page's guest session has ended, or the token has no time left to post, the
        // page goes its own way for that (`sessionEnded`); where the route refuses the form, the page says so with
        // the accounts as the way on. This function's caller is handed no failure for any of it.
        await visitorFirst({
            session,
            now: () => Date.now(),
            post: (address, init) => fetch(address, init),
            keep: async () => {
                const record = await fetchRecord(siblingOrigin("auth-sig"), account, session.token).catch(() => undefined);
                const back = new URL(window.location.href);
                for (const name of ["vg", "vg_error"]) back.searchParams.delete(name);
                back.hash = "";
                // (With where the last step goes: the return from the vault's page makes it at once, last-step.ts.)
                const last = lastStep(await resolveAppOrigin(destination.app), query);
                rememberApp(destination.app);
                // THE VAULT'S FRAME IN THIS PAGE MAY HAVE NO KEY OF THE ACCOUNT'S (gofractally/psibase#3252): the
                // account was made on the vault's own page, which a sign-up reaches by none of these pages, or what
                // the frame kept is gone. The frame is asked for a request of its own, and the vault's own page,
                // where the visitor is going anyway, hands the account's signing key back sealed to it in the visit
                // in which it gives the app's pages their keys (`resumeHandOver` hands it to the frame). Nothing
                // where the frame keeps a key or shares the vault's storage, and not asked for an account from a key
                // file, which has no vault to take a key from.
                // (Asked here, with what is kept: the record below says whether it was.)
                const keyFile = loadDevice().accounts.find((a) => a.name === account)?.source === "imported";
                const signer = entry?.owed?.signer ?? (keyFile ? undefined : await vaultKeyRequest(account));
                keepForVaultReturn({
                    token: session.token,
                    exp: session.exp,
                    visitorOnly,
                    app: destination.app,
                    path: destination.path,
                    at: Date.now(),
                    action: last.action,
                    entering: fromEnteringPage(),
                    again: last.again,
                    back: back.href,
                    // (A login this round did not make is not taken back where the vault's page gives nothing: quiet-entry.ts.)
                    ...(entry && !takesLoginBack(entry.round, entry.login) ? { loginStays: true } : {}),
                    account,
                    ...(signer ? { keyAsked: true } : {}),
                    ...(entry?.owed ? { loginOwed: true } : {}),
                });
                return { record, back: back.href, keyFile, signer };
            },
            // THIS PAGE'S RECORD HAD THE APP ENTERED AS THE ACCOUNT, and nobody pressed for the round: the vault is
            // told so for this one visit to its own page, which gives the app's pages again what they were given
            // before, where its own records say the same, and asks as ever where they do not (Vault
            // enter/again.ts). The note's mark goes in the address below and nowhere else: the note is that visit's.
            // ALSO IN THE DOCK'S OWN ROUND THAT CAME WITH THE VAULT'S REQUEST (quiet-entry.ts rule 5, `leavesNote`;
            // gofractally/psibase#3359): the keys under the dock's pages are placed again with no question where the
            // vault's own two conditions hold, and with its question where they do not. Nothing else of a quiet
            // round is that round's: `quiet` below is as the address says.
            // AND IN THE ROUND IN WHICH THIS LOAD TOOK UP AN ARRIVAL of the account at the app, with the vault's
            // request (quiet-entry.ts rule 6; gofractally/psibase#3413): the round the arriving frame sends a new
            // account on where its storage is kept apart (../arrive.ts). The vault's own page made that grant a
            // moment ago and gives it again unasked where its own two conditions hold; without the note every
            // sign-up there ended on its question.
            tell: async () =>
                entry && leavesNote(entry.round, { dock: isDockRound(query, destination.app), withRequest: fromEnteringPage(), arrival: arrivedAt(arrivedNow, destination.app, account) })
                    ? await tellVaultEntered(destination.app, account)
                    : undefined,
            leave: ({ record, back, keyFile, signer }, entered) => {
                const handle = lastHandle();
                // (In place of this page: Back from the app is not to land in the middle of the round.)
                window.location.replace(
                    vaultPageAddress(siblingOrigin("vault"), query, {
                        account,
                        app: destination.app,
                        back,
                        handle,
                        owner: record ? String(record.owner.seq) : undefined,
                        active: record ? String(record.active.seq) : undefined,
                        keyFile,
                        quiet: isQuiet(),
                        entered,
                        signer,
                        // (Where that page has to ask for what opens the account: its secret key, for a key account.)
                        byKey: signsInHere(account) === "key",
                    }),
                );
            },
            // (The words the page waits under where it makes a login anew: `loginAnew`.)
            waiting: () => working("Welcome back", `Opening ${destination.app}.${rootName}`),
            // (The screen of a sign-out that is not done yet: one sentence, "Try again", the accounts.)
            says: (said, again) => showNotSignedOut(said, again),
            // (As where the node no longer honours the session of a tab that came straight back: `begin`.)
            ended: () => sessionEnded(SESSION_ENDED),
            refused: (said) => showRefusedRequest(said),
        });
        return new Promise<void>(() => undefined);
    }
    await postSession(session, visitorOnly);
};

/** "quiet": see ./quiet.ts. A person's press (`asked=1`) is never quiet. */
const isQuiet = (): boolean => isQuietRound(query, window.sessionStorage, destination.app, Date.now());

/** What is kept, for this tab, while the visitor is on the vault's own page on the way into the app (last-step.ts `HandOver`). */
const HAND_OVER_KEY = "psibase.sign-in.hand-over.v1";

/**
 * The vault's own page gave the app's pages nothing (the visitor said no, or
 * nobody was there to ask): NOBODY IS SIGNED IN TO THE APP. On the way to
 * the vault's page the account was signed in to the app for the plugins
 * (`enterApp`), which gives the app's host its session at once; left so, the
 * node took the visitor for the account on a page whose own frames, having
 * no key, said nobody was signed in. So it is taken back.
 */
const undoLogin = async () => {
    await logoutFor(destination.app).catch((e) => console.warn(e));
};

/** This tab came back from the vault's own page with `account`'s login owed and no key for it (`resumeHandOver`): noted for the one try that follows (`enterApp`). */
const owedWithoutKey = (account: string) => `psibase.sign-in.owed-without-key.${account}`;

/**
 * BACK FROM THE VAULT'S OWN PAGE AS AN ACCOUNT THE DOCK HAS SIGNED OUT SINCE THE TAB LEFT (enter.ts `refusedReturn`;
 * gofractally/psibase#3409): the return is read as one that brought no key, with the app's login owed. The address
 * and this tab's record are made to say so HERE, before `resumeHandOver` reads either and before anything is taken
 * from the vault's frame; that function's own "no key came" branch does the rest. (The record's mark is in place by
 * now: a sign-out the frame under the dock's page noted is taken up before this, `begin`.)
 */
const readRefused = (): void => {
    const refused = refusedReturn({ href: window.location.href, kept: window.sessionStorage.getItem(HAND_OVER_KEY), now: Date.now() }, signedOutHere);
    if (!refused) return;
    window.history.replaceState(window.history.state, "", refused.href);
    window.sessionStorage.setItem(HAND_OVER_KEY, refused.kept);
};

/**
 * At page load: back from the vault's own page (`vg=1`). The marks and the
 * fragment are taken out of the address; if this tab was on its way into
 * this app a moment ago, the session is handed over now, with the sealed
 * grant the vault returned, if it returned one. True if that was done.
 *
 * FIRST, WHERE THE VAULT'S FRAME HERE WAS ASKED FOR A REQUEST ON THE WAY OUT
 * (gofractally/psibase#3252): what the vault's page sealed for it (the
 * fragment's `vk`) is handed to that frame, which keeps the account's
 * signing key from it, and goes nowhere else: it is out of the address
 * before anything is asked, and no address this page writes has it. THEN,
 * where the app's login was owed, it is made, with that key. Only then is
 * the session posted. Where the login is owed and no key came (the vault's page
 * made no grant, or the frame could not take what it sealed), nothing is
 * posted, and the account's passkey is asked for, as it was before.
 */
const resumeHandOver = async (): Promise<boolean> => {
    if (query.get("vg") !== "1") return false;
    // (AS AN ACCOUNT THE DOCK HAS SIGNED OUT SINCE: read as a return that brought no key, with the login owed. `readRefused`.)
    readRefused();
    // (What the address says, each text only in its own form, and the address without the marks: enter.ts `readReturn`.)
    const { here, sealed, carried, error } = readReturn(window.location.href);
    window.history.replaceState(window.history.state, "", here);
    let kept: HandOver | undefined;
    try {
        kept = JSON.parse(window.sessionStorage.getItem(HAND_OVER_KEY) ?? "null") as HandOver;
    } catch {
        kept = undefined;
    }
    window.sessionStorage.removeItem(HAND_OVER_KEY);
    // ONLY WHERE THIS TAB WAS ON ITS WAY INTO THIS APP A MOMENT AGO, by its own record of it, KEPT FOR THIS VERY
    // ADDRESS (enter.ts `returnsTo`): `vg`, `vg_error` and the fragment are words in an address, which any page
    // that holds the window can write, and what follows them posts the session with what the fragment carried or
    // takes the app's sign-in back. Without the record the marks are out of the address and the visit goes on as
    // any other.
    const ours = kept && returnsTo(kept, here, Date.now()) ? kept : undefined;
    // THE REQUEST THE VAULT'S FRAME HERE KEEPS WAITING DOES NOT OUTLIVE THE ROUND (enter.ts `requestOnReturn`): it is
    // handed its answer further down, which uses it up, or it is dropped now, before anything else is done: on
    // "Not now", on a round nobody was there to answer, where the vault's page stopped or sealed nothing for the
    // frame, and in a tab that has no record of this round.
    const request = requestOnReturn(ours, { carried, error });
    if (request === "drop") await vaultKeyDrop();
    if (!ours) return false;
    kept = ours;
    // THE APP IS THE ONE THE ROUND SIGNED THE ACCOUNT IN TO, BY THE NAME THE RECORD HAS. This page has read the app's
    // name out of its address and nothing more yet; the name the app is signed in under is found further on in
    // `start` (a name whose host the node redirects to another app's). What follows takes a login back, makes one, or
    // posts the session: each for the app of the round.
    // (WRITTEN BY destination.ts `takeRecorded`, which takes only a record `returnsTo` accepted: `ours`.)
    takeRecorded(destination, ours);
    if (error === "quiet") {
        // The app sent the visitor here by itself and the vault's page would have had to ask:
        // nothing was asked or given, and the visitor goes back to the page they opened.
        // (The app's login is taken back only where this round made it: `loginStays`, quiet-entry.ts.)
        window.sessionStorage.removeItem(BOUNCE_KEY);
        window.sessionStorage.removeItem(QUIET_KEY);
        if (!kept.loginStays) await undoLogin();
        window.location.replace(`${await resolveAppOrigin(destination.app)}${destination.path}`);
        return true;
    }
    if (error) {
        // The visitor did not let the app use the account (or the vault's
        // page could not): nobody is signed in to the app. The accounts are
        // shown, to choose again or not.
        window.sessionStorage.removeItem(BOUNCE_KEY);
        if (!kept.loginStays) await undoLogin();
        go("account");
        return true;
    }
    const account = typeof kept.account === "string" ? kept.account : "";
    const placed = request === "answer" && carried !== undefined && (await vaultKeyFinish(account, carried));
    if (kept.loginOwed === true) {
        if (!account) return false;
        if (!placed) {
            // NO KEY CAME, AND THE LOGIN IS STILL OWED: the account's passkey, as before. By the first screen's
            // log-in for that name, on this page's own word, as the accounts' screen sends a visitor whose account
            // has no key here (switch-sent.ts `reloginParams`). And noted for this tab, so that the try that follows
            // the passkey owes nothing again if it too finds no key (`enterApp`).
            window.sessionStorage.removeItem(BOUNCE_KEY);
            window.sessionStorage.setItem(owedWithoutKey(account), String(Date.now()));
            window.location.replace(
                `${window.location.pathname}?${new URLSearchParams({
                    ...(destination.explicit ? { app: destination.app, path: destination.path, ...enterParams() } : {}),
                    ...reloginParams(destination.explicit ? destination.app : "", account),
                })}`,
            );
            return true;
        }
        working("Signing you in", `as ${account}`);
        try {
            // (The destination is the app the record was kept for: compared above. And this page's record is told of
            // the login where it is made, as everywhere a sign-in page signs an app in.)
            // AND OF THE KEY THAT SIGNED IT (device.ts `loginProvingKey`; gofractally/psibase#3411, #3418): the vault's
            // own page derived it with the passkey, which was not used on this page, so nothing here wrote the two
            // numbers the record has for the account. THIS LOGIN, THE OWED ONE, IS SIGNED ANEW by the key just
            // placed: the first try failed for want of the key, which leaves no token kept for the app and the
            // account, and host:login either makes a login from a kept token or signs it (Host plugin
            // login/src/kept_token.rs). A login the network took that a key signed proves the key kept here is the
            // account's present one, and the record then names the network's numbers. ONE MADE FROM A KEPT TOKEN
            // PROVES NOTHING OF THE KEY: the rule is handed the token kept (`tokenFor`), asks for it just before the
            // login, and tells the record only where there was none. NOT CLOSED: a token another tab on these pages
            // keeps between that read and the plugin's own, one call wide (the rule's own words say what it would
            // cost). This line hands the rule the page's three doings and decides nothing.
            await loginProvingKey(account, {
                keysNow: (name) => fetchRecord(siblingOrigin("auth-sig"), name, loadGuestSession()?.token),
                keptToken: () => tokenFor(destination.app, account),
                login: async () => {
                    await loginFor(destination.app, account);
                    rememberChoice(destination.app, account);
                },
            });
        } catch (e) {
            // The key is here and the login was still not made (the account is paused or frozen, or the network
            // refused): said, with the accounts to choose from, as for any login that fails.
            console.warn(e);
            window.sessionStorage.removeItem(BOUNCE_KEY);
            go("account", { failed: account });
            return true;
        }
    }
    await postSession({ token: kept.token, exp: kept.exp }, kept.visitorOnly, sealed);
    return true;
};

/**
 * The last step. Opened from an app's entering page (`enter`), the session
 * goes back THERE: a top-level form post to `<app>/common/enter`, the same
 * fields as ever in its body (and `again=1` on the second round), and the
 * sealed grant, when the vault returned one, in the address's FRAGMENT,
 * which no server is sent. The post itself carries the token to the node,
 * and the node's answer, the entering page, sets the cookies: the visitor's
 * and, unless the form says `visitorOnly`, the app host's session. Only then
 * does that page ask the vault's frame there, and it goes into the app once
 * the frame has the key or says none was needed.
 * Not opened that way: `/common/accept-session`, as before.
 */
const postSession = async (session: Pick<GuestSession, "token" | "exp">, visitorOnly = false, sealedGrant?: string) => {
    rememberApp(destination.app);
    const appOrigin = await resolveAppOrigin(destination.app);
    const maxAge = Math.max(0, session.exp - Math.floor(Date.now() / 1000));
    const last = lastStep(appOrigin, query, sealedGrant);
    // THE SESSION IS POSTED INTO THE APP: the tab's mark, for the arrival that may follow (arrival-does.ts R1).
    noteRound(window.sessionStorage, NOTES, "posts", Date.now());
    // In place of this page's entry in the history (last-step.ts).
    leaveBy(last.action, {
        token: session.token,
        path: destination.path,
        maxAge: String(maxAge),
        ...(visitorOnly ? { visitorOnly: "1" } : {}),
        ...(last.again ? { again: "1" } : {}),
    });
    // (This page is being replaced: nothing after this is to run.)
    await new Promise<never>(() => undefined);
};

// ------------------------------------------------------------ return leg

// If an app sends the visitor straight back here after we returned them, the
// session is not being accepted. Stop instead of bouncing forever.
// THE TAB'S NOTES OF THIS APP (arrival-does.ts; gofractally/psibase#3394), by the app's name as the address has it:
// the mark of a session this page posted into the app, written where it is posted (`postSession`, last-step.ts) and
// taken by the first arrival that reads it; when the page last let an arrival with a cause through; and the one
// further attempt it makes by itself when an app sends the visitor back although the node honours this browser's
// session. What an arrival within eight seconds of the post comes to is that file's one rule (`begin`).
const NOTES = notesFor(destination.app);
const BOUNCE_KEY = NOTES.posted;
const RETRY_KEY = NOTES.retried;

// The person's own press of "Try again" on the screen below, for the one
// load that follows it (once-more.ts).
const TRY_AGAIN_KEY = tryAgainKey(destination.app);

/**
 * The visitor is signed in and the app still sent them back. The page says
 * what happened and offers to try again or to go to their accounts; it ends
 * nothing by itself. `keyKept`: whether a key of the account is kept
 * (once-more.ts `keyKeptNow`), which decides whether the passkey is said not
 * to be needed (once-more.ts `refusedWords`). "TRY AGAIN" IS THE PERSON'S OWN
 * PRESS: it is noted for the one load that follows, which is a round they
 * pressed for and makes the app's login anew (`loginAnew`).
 * (Of an account that signs in here with its secret key the sentence says the
 * key, not a passkey; of one whose key was brought in from a key file, the key
 * file: device.ts `wayBackHere`.)
 */
const showRefused = (account: string, keyKept: boolean | undefined) => {
    document.title = `Signed in · ${rootName}`;
    $("refused-title").textContent = `You are signed in as ${account}`;
    $("refused-detail").textContent = refusedWords(`${servedAt}.${rootName}`, keyKept, wayBackHere(account));
    $("refused-detail").hidden = false;
    $("btn-refused-retry").textContent = "Try again";
    $("btn-refused-retry").onclick = () => {
        forgetNotes(window.sessionStorage, NOTES);
        noteTryAgain(window.sessionStorage, TRY_AGAIN_KEY, Date.now());
        window.location.replace(pressedAddress(window.location.pathname, window.location.search));
    };
    $("btn-refused-accounts").onclick = () => go("manage");
    show("refused");
};

/**
 * THE APP NAMED IS ONE OF THE NODE'S OWN SERVICES (node-own.ts; gofractally/psibase#3386): the page says that it is no
 * app, by the host it refuses, and nothing else of it runs. ONE PRESS, to the person's accounts, WITH NO APP NAMED: an
 * address that named the same app again would end on this screen again.
 */
const showNotAnApp = (name: string) => {
    document.title = `Sign in · ${rootName}`;
    $("refused-title").textContent = notAnAppWords(name, rootName);
    $("refused-detail").textContent = "";
    $("refused-detail").hidden = true;
    $("btn-refused-retry").textContent = NOT_AN_APP_PRESS;
    $("btn-refused-retry").onclick = () => leave(`${window.location.pathname}?${new URLSearchParams({ step: "manage" })}`, true);
    $("btn-refused-accounts").hidden = true;
    show("refused");
};

/**
 * What this page can say of the key the vault's frame keeps for `account` (once-more.ts, gofractally/psibase#3369):
 * whether one is kept (`vault`), and whether it is one the account no longer has (`replaced`: device.ts
 * `keptKeyReplaced`). The account's key record is read only where a key is kept and this browser's record has the
 * account; where it cannot be read, nothing is said of "replaced". THE RULE IS AWAY FROM THE PAGE, held by a test
 * (device.ts `keptKeyOf`); this hands it the page's two doors.
 * `apart`: the vault's frame here does not see the vault's own storage, so its "no" is not the device's and this
 * page's own record speaks in its place (device.ts `keyKeptOnDevice`; gofractally/psibase#3411). SAID ONLY BY THE
 * DOCK'S QUIET ROUND (quiet-entry.ts rule 7: `enterApp`, `keptKeyOnDevice`). The roads of once-more.ts do not say
 * it: there the frame's answer alone decides, as it did.
 */
const keptKey = (account: string, apart = false): Promise<{ vault: boolean | undefined; replaced: boolean }> =>
    keptKeyOf(account, apart, {
        frameKeeps: vaultKeepsKey,
        keysNow: (name) => fetchRecord(siblingOrigin("auth-sig"), name, loadGuestSession()?.token),
    });

/** `keptKey` for the dock's quiet round that failed (quiet-entry.ts rule 7, `afterFailedEntry`): told whether the vault's frame here is kept apart, as `enterApp` asks it. */
const keptKeyOnDevice = async (account: string) => keptKey(account, window.top === window && !(await vaultSharesStorage()));

/** The account the first screen says, IN THIS DOCUMENT, that its keys were replaced (`showReplaced`). */
let replacedShown: string | undefined;

/**
 * Leaves for the destination as `account`. Nobody enters an app without an
 * account: a visitor who has only a passkey stays on this page until they
 * have one.
 */
const enterApp = async (session: GuestSession, account: string | undefined, signedIn = false) => {
    if (!account) {
        go("account");
        return;
    }
    // THE ROUND ENTERS. Whether its session is posted is not known yet: the tab may go to the vault's own page, which
    // asks, and stand there. The tab's mark is the post's (`postSession`), and the rule writes nothing for this step
    // (arrival-does.ts R1; gofractally/psibase#3394).
    noteRound(window.sessionStorage, NOTES, "enters", Date.now());
    // WHAT KIND OF ROUND THIS IS (quiet-entry.ts): whether nobody pressed for it, and whether this page's own record
    // has the app entered as the account, read AS IT STANDS, before the round's own choice is written below.
    const round: QuietEntry = { quiet: isQuiet(), entered: choiceFor(destination.app) === account };
    // (Whether the plugins here held the app's session as the account BEFORE the login below: asked only where the
    // answer is used, in a round that would put back what was there. One that cannot be asked: not held.)
    const held = !signedIn && tellsVault(round) && (await tokenFor(destination.app, account).catch(() => undefined)) !== undefined;
    let login: Login = "none";
    let owed: { signer: string } | undefined;
    try {
        if (!signedIn) await loginFor(destination.app, account);
        // This app, and no other: different apps may be different accounts,
        // and each keeps its own until it is switched there
        // (gofractally/psibase#2328).
        rememberChoice(destination.app, account);
        if (!signedIn) {
            login = held ? "held" : "made";
            // (A key is here: what an earlier return without one left for this tab is over.)
            window.sessionStorage.removeItem(owedWithoutKey(account));
        }
    } catch (e) {
        // NO KEY HERE TO SIGN THE LOGIN WITH (the browser ended, and with it what the vault's frame in this page
        // kept), in a round nobody pressed for, into an app this page's record has entered as the account: the
        // round goes on without one, and the record stands as it is. The vault's own page decides what the app's
        // pages are given. (Whether there is a vault's own page to go by is asked only for such a round.)
        // (And for a login that failed for want of the key, in any round: see below.)
        const apart = (tellsVault(round) || forWantOfKey(e)) && window.top === window && !(await vaultSharesStorage());
        // NOT WHERE THE KEY KEPT HERE WAS REPLACED ELSEWHERE, in the dock's round at an app's place
        // (gofractally/psibase#3411; quiet-entry.ts rule 7, asked before this one: `goesOnUnlessReplaced`). The node
        // takes no sign-in made before the key was replaced, so there is no kept login to go on with: the failure is
        // the caller's below, as in a browser with no vault's own page to go by, and `goToDestination` ends on this
        // page's screen for that state. (`keptKey` is asked only for such a round, and once more by the caller's rule.)
        // (AND IT IS TOLD `apart`: once the browser ended the frame here keeps nothing, on any device and every day.
        // Its "no" is then not the device's, and this page's own record speaks for it. device.ts `keyKeptOnDevice`.)
        if (!(await goesOnUnlessReplaced(round, { app: destination.app, path: destination.path }, apart, e, () => keptKey(account, apart)))) {
            // NO KEY HERE, IN A ROUND A PERSON PRESSED FOR (gofractally/psibase#3252): the account was made on the
            // vault's own page, which no sign-up reaches by this one, so the vault's frame in this page never had
            // its key. The passkey is not asked for that. THE LOGIN IS OWED (enter.ts `owesLogin`): the visitor
            // goes on to the vault's own page, which asks what it asks, and hands the frame here the account's
            // signing key in the visit in which it gives the app's pages theirs. The login is made when the visitor
            // is back (`resumeHandOver`).
            // AND WHERE THE FRAME KEEPS A KEY THAT IS NOT THE ONE THE NETWORK TAKES (the account's signing key was
            // replaced on another device): THE FRAME IS TOLD THAT THE LOGIN WAS JUST REFUSED FOR WANT OF THE KEY
            // (passkey.ts `vaultKeyRequest`, `refused`), and gives its request all the same. The login is owed there
            // too, and the round goes by the vault's own page, which asks what it asks BEFORE the passkey is used.
            // Where the frame gives no request to carry there (it could not be asked, or says after all that it
            // shares the vault's storage), nothing is owed and the failure is the caller's, as before: the passkey.
            let signer: string | undefined;
            if (forWantOfKey(e)) {
                const without = owedWithoutKey(account);
                const cameBackWithout = Date.now() - Number(window.sessionStorage.getItem(without) ?? 0) < 10 * 60 * 1000;
                window.sessionStorage.removeItem(without);
                const keyFile = loadDevice().accounts.find((a) => a.name === account)?.source === "imported";
                if (owesLogin({ quiet: round.quiet, apart, keyFile, cameBackWithout }, e)) signer = await vaultKeyRequest(account, true);
            }
            if (!signer) throw e;
            owed = { signer };
            // (The account is this page's choice for the app from here on, as where the login is made at once: the
            // round may first go by the app's entering page for a request, and comes back for this account.)
            rememberChoice(destination.app, account);
        }
    }
    await submitSession(session, true, account, { round, login, ...(owed ? { owed } : {}) });
};

/** The key the network takes for `account` now (key-again.ts): the two numbers of its key record. Nothing: no such record. */
const keyNow = async (account: string): Promise<KeyNow | undefined> => {
    const record = await fetchRecord(siblingOrigin("auth-sig"), account, loadGuestSession()?.token);
    return record ? { owner: String(record.owner.seq), active: String(record.active.seq) } : undefined;
};

/**
 * THE PAGE DOES NOT ASK FOR THE PASSKEY BY ITSELF (key-again.ts): it asked for this key of the account already, or
 * the network could not say which key that is. It says what is so, in the words of the dock's note, with ONE press
 * (`press`) and the accounts as the other way. The press is the person's: it asks, whatever the tab keeps.
 * (It asks an account that signs in here with its secret key for the key, and its label says so: `signsInHere`.)
 * (And for an account whose key was brought in from a key file the press opens the form for one, `askPasskey`, and
 * its label says the key file: `wayBackHere`; gofractally/psibase#3409.)
 */
const showNoKey = (account: string, press: () => void) => {
    const words = noKeyWords(account, wayBackHere(account));
    document.title = `Signed in · ${rootName}`;
    $("refused-title").textContent = words.said;
    // (One sentence says it: no second line, and no empty one in its place.)
    $("refused-detail").textContent = "";
    $("refused-detail").hidden = true;
    $("btn-refused-retry").textContent = words.press;
    $("btn-refused-retry").onclick = press;
    $("btn-refused-accounts").onclick = () => go("manage");
    show("refused");
};

/**
 * A SIGN-OUT THAT IS NOT DONE YET, on the page's one-sentence screen: who stayed (`said`), "Try again" (`again`, the
 * same thing asked once more) and the accounts as the other way. For this page's own "Sign out of this browser" and
 * for the dock's sign-out whose key the vault did not say it forgot (key-stands.ts): the same kind of failure, the
 * same screen. And for the post that tells the node of the visitor on the way to the vault's own page, where it is
 * not answered, or by none of the route's own answers (visitor-first.ts): what was asked is not done, and may be
 * asked once more.
 */
const showNotSignedOut = (said: string, again: () => void) => {
    $("refused-title").textContent = said;
    $("refused-detail").textContent = "";
    $("refused-detail").hidden = true;
    $("btn-refused-retry").textContent = "Try again";
    $("btn-refused-retry").onclick = again;
    $("btn-refused-accounts").onclick = () => go("manage");
    show("refused");
};

/**
 * A REQUEST THE NETWORK REFUSES, AND WOULD REFUSE THE SAME AGAIN, on the page's one-sentence screen: `said`, and ONE
 * PRESS, to the person's accounts (the press of `showNotAnApp`, with the app still named). No "Try again". For the
 * post that tells the node of the visitor on the way to the vault's own page, where the route refuses its form
 * (visitor-first.ts).
 */
const showRefusedRequest = (said: string) => {
    $("refused-title").textContent = said;
    $("refused-detail").textContent = "";
    $("refused-detail").hidden = true;
    $("btn-refused-retry").textContent = NOT_AN_APP_PRESS;
    $("btn-refused-retry").onclick = () => go("manage");
    $("btn-refused-accounts").hidden = true;
    show("refused");
};

/**
 * A NEW ACCOUNT'S FIRST TRANSACTION NEEDS THE NAME'S PASSKEY, AND THE PAGE DOES NOT ASK FOR IT BY ITSELF
 * (activate-round.ts), on the page's one-sentence screen: the sentence, and ONE PRESS, which asks for the passkey on
 * the vault's page (`press`). Nothing was sent.
 */
const showPasskeyNeeded = (name: string, press: () => void) => {
    const words = passkeyNeededWords(name);
    $("refused-title").textContent = words.said;
    $("refused-detail").textContent = "";
    $("refused-detail").hidden = true;
    $("btn-refused-retry").textContent = words.press;
    $("btn-refused-retry").onclick = press;
    $("btn-refused-accounts").hidden = true;
    show("refused");
};

/**
 * The account is logged in to again with its passkey, which makes the vault take its present key: this page sends
 * itself there, on its own word (switch-sent.ts `reloginParams`), to an address that says nothing of the round that
 * brought the tab here. The visitor is told afterwards that what they were doing was not sent.
 */
const toRelogin = async (account: string) => {
    // Why: if the vault keeps a key for the account and it is not the one the network takes, the account's signing
    // key was changed on another device. That is said afterwards; where the vault keeps none (or cannot be asked),
    // the wording stays neutral.
    const replaced = (await vaultKeepsKey(account)) === true;
    window.location.replace(
        `${window.location.pathname}?${new URLSearchParams({
            app: query.get("app") ?? "",
            path: query.get("path") ?? "/",
            ...enterParams(),
            ...reloginParams(query.get("app") ?? "", account),
            again: replaced ? "replaced" : "1",
        })}`,
    );
};

/** The account whose passkey opened it IN THIS DOCUMENT (`signIn`): a login that still finds no key is not put right by asking for it again. */
let openedHere: string | undefined;

/**
 * THE LOG-IN OF AN ACCOUNT WHOSE KEY WAS BROUGHT IN FROM A KEY FILE (device.ts `wayBackHere`; gofractally/psibase#3409):
 * the accounts' own form for a key file, with the account's name filled in on this page's word (`go`, switch-sent.ts
 * `noteTakeover`). The account has no passkey, and none is asked for it. WHERE THIS PAGE HOLDS A SESSION the form is
 * gone to at once and nothing is asked. WHERE IT HOLDS NONE the form is reached as the first screen's own "Sign in
 * with a key file" reaches it (`takeOverWith`): the device is asked for the visitor's passkey first, for the page's
 * session, which the form needs; not for a passkey of the account's.
 */
const toKeyFile = (account: string): void => (loadGuestSession() ? go("account", { intent: "import", account }) : void takeOverWith(account, "import"));

/**
 * The passkey of `account` is asked for where the page stands, as when the name is typed on the first screen.
 * BY THE ACCOUNT'S OWN WAY, as "Log in" with the name typed asks: its secret key where this browser's record says it
 * signs in here with that, and then no passkey is asked for (device.ts `chooseWayFor`; gofractally/psibase#3310).
 * For every round that comes here for one account: the one the page makes by itself, the `relogin` arrival, and the
 * press on the screen that says this device has no key.
 * AN ACCOUNT WHOSE KEY WAS BROUGHT IN FROM A KEY FILE HAS NO PASSKEY TO BE ASKED FOR (gofractally/psibase#3409): its
 * way back in is the form for a key file, with its name filled in (`toKeyFile`), and no passkey is asked for it.
 * `pressed`: A PERSON PRESSED FOR IT (the press on the screen that says this device has no key; an arrival this page
 * sent itself to after a row's press). Not where the page asks by itself: the log-in is then nobody's choice of the
 * account for the app, and the vault's own page is told nothing (`signIn`).
 */
const askPasskey = async (account: string, pressed = false) => {
    if (chooseWayFor(account) === "key-file") return toKeyFile(account);
    renderWelcome();
    $<HTMLInputElement>("start-name").value = account;
    await signIn(undefined, pressed);
};

/**
 * An account could not be signed in to an app because the vault holds no
 * key for it in this browser. (A locked vault has a way of its own: the
 * vault's unlock page, see vault-locked.ts.) The account's
 * passkey puts that right (the vault derives the key again and keeps it),
 * so it is asked for, as when the name is typed on the first screen. BY
 * ITSELF ONLY ONCE FOR ONE KEY (key-again.ts `retry`): true if the passkey
 * was asked for, or the page said why it was not, with the press that asks;
 * false where the failure is the caller's to say.
 */
const keyAgain = async (e: unknown, account: string): Promise<boolean> => {
    const what = await retry({
        wantOfKey: forWantOfKey(e),
        opened: openedHere === account,
        dock: isDockRound(query, destination.app),
        tab: window.sessionStorage,
        account,
        keyNow,
    });
    if (what === "caller") return false;
    // (The screen's press is the person's; the passkey asked for with no screen is the page's own doing.)
    if (what === "says") showNoKey(account, () => void askPasskey(account, true));
    else await askPasskey(account);
    return true;
};

/**
 * THE APP'S SESSION IS ENDED AND ITS LOGIN MADE ANEW (once-more.ts): by the
 * page itself only where a key of the account is kept (`onceMore`), and on
 * the person's own press of "Try again". Where the login cannot be signed
 * for want of the key, the account's passkey is asked for, once
 * (`keyAgain`); where that does not help, the page says so.
 */
const loginAnew = async (session: GuestSession, account: string, keyKept: boolean | undefined) => {
    working("Welcome back", `Opening ${destination.app}.${rootName}`);
    await logoutFor(destination.app).catch((e) => console.warn(e));
    try {
        await enterApp(session, account);
        return;
    } catch (e) {
        console.warn(e);
        if (await keyAgain(e, account)) return;
    }
    showRefused(account, keyKept);
};

/**
 * The account step, WHERE THE PAGE STANDS: no account is chosen for this app,
 * and the visitor is to choose. The address becomes the step's own (so that a
 * reload shows it again) and the step is run; the page is not loaded anew.
 * Going there by its address cost a load and, worse, left the address that
 * goes on by itself behind it in the tab's history: Back from the accounts
 * came straight back to them, and Back from the app, once an account was
 * chosen, ran the round again.
 */
const toAccountStep = async (session: GuestSession) => {
    const params = new URLSearchParams({
        step: "account",
        ...(destination.explicit ? { app: destination.app, path: destination.path, ...enterParams() } : {}),
    });
    window.history.replaceState(window.history.state, "", `${window.location.pathname}?${params}`);
    step = "account";
    accountStep = true;
    const { runAccountStep } = await import("./account");
    await runAccountStep(pageContext(session));
};

/**
 * The account step FOR ONE ACCOUNT (`intent`, `name`), WHERE THE PAGE STANDS, as `toAccountStep`: the address becomes
 * the step's own and the step is run in this document. For the admin page's request (handover-request.ts), back from
 * the vault's page with the passkey: going there by its address loaded this page a second time in a row, between the
 * vault's page and the admin page, to show nothing new. The page is signed in by now and says so, as a load would.
 */
const toTakeoverStep = async (session: GuestSession, intent: "recover" | "import", name: string) => {
    const params = new URLSearchParams({
        step: "account",
        ...(destination.explicit ? { app: destination.app, path: destination.path, ...enterParams() } : {}),
        intent,
        account: name,
    });
    window.history.replaceState(window.history.state, "", `${window.location.pathname}?${params}`);
    step = "account";
    accountStep = true;
    const device = loadDevice();
    const who = device.current ?? "No account yet";
    $("foot-id").textContent = device.displayName ? `${device.displayName} · ${who}` : who;
    $("btn-forget").hidden = false;
    const { runAccountStep } = await import("./account");
    await runAccountStep(pageContext(session));
};

/** The accounts that arrived at an app without passing these pages, taken up on this load (arrived-list.ts). */
let arrivedNow: Arrival[] = [];

const goToDestination = async (session: GuestSession, celebrate: boolean, first = false) => {
    // An app is entered as the account chosen for it. A visitor who has not
    // chosen for this app is asked, so an app never learns of an account
    // the visitor uses elsewhere; one with no account yet goes on to make
    // one. The exception is the dock, which while it has no account of
    // its own is entered as whoever this browser is signed in as
    // (device.ts accountFor).
    const account = accountFor(destination.app) || undefined;
    if (!account) {
        // Sent here by the app itself ("quiet", below): no question.
        if (isQuiet()) {
            window.location.replace(`${await resolveAppOrigin(destination.app)}${destination.path}`);
            return;
        }
        await toAccountStep(session);
        return;
    }
    if (celebrate) {
        // (`first`: the log-in that follows a new account's first transaction (`signIn`). "Back" is not said of it.)
        $("done-detail").textContent = first ? `Welcome, ${account}` : `Welcome back, ${account}`;
        show("done");
        await new Promise((r) => setTimeout(r, 900));
    }
    // (Whether this page's record has the app entered as the account, AS IT STANDS before the login is tried: what
    // the round was, for the rule below.)
    const entered = choiceFor(destination.app) === account;
    try {
        // (An account that arrived at this app a moment ago is signed in there already: arrived-list.ts `arrivedAt`.)
        await enterApp(session, account, arrivedAt(arrivedNow, destination.app, account));
    } catch (e) {
        // The account could not be signed in (paused, frozen, its key was
        // replaced elsewhere, or the network refused). Say so and let the
        // visitor choose.
        console.warn(e);
        // WHAT THE PAGE DOES THEN IS ONE RULE, held by a test away from the page (quiet-entry.ts `afterFailedEntry`);
        // this line hands it the round and the page's own doings, and decides nothing.
        // - The vault holds no key for the account in this browser: the account's passkey puts that right, so it
        //   is asked for, as when the name is typed on the first screen. By itself only once for one key
        //   (`keyAgain`); if that did not help, the failure is said.
        // - "quiet": an app that serves visitors (the dock) sent a signed-in browser here by
        //   itself, to be entered with no question. Nobody asked for anything, so nothing is asked: the visitor
        //   goes back to the page they opened, as a visitor.
        // - EXCEPT, in the dock's quiet round at an app's place, where the key kept here was replaced on another
        //   device (gofractally/psibase#3411): the page sends itself to its screen for that state (`showReplaced`,
        //   by the line its accounts send a visitor by: account.ts `enter`). Still nothing is asked by itself.
        //   (What is kept is asked of the DEVICE, as `enterApp` asked it: `keptKeyOnDevice`.)
        await afterFailedEntry(e, {
            round: { quiet: isQuiet(), entered },
            going: { app: destination.app, path: destination.path },
            account,
            keptKey: keptKeyOnDevice,
            tab: window.sessionStorage,
            pathname: window.location.pathname,
            enter: enterParams,
            word: reloginParams,
            replace: (address) => window.location.replace(address),
            back: async () => window.location.replace(`${await resolveAppOrigin(destination.app)}${destination.path}`),
            keyAgain,
            accounts: (failed) => go("account", { failed }),
        });
    }
};

// ------------------------------------------------------------------ flow

const describeFailure = (e: unknown): string | undefined => {
    if (e instanceof Cancelled) return undefined; // The visitor changed their mind.
    if (e instanceof Error && e.message) return e.message;
    return "Something went wrong. Try again.";
};

type Mode = "auto" | "create" | "existing";

const loadRememberedCredential = (): Uint8Array | undefined => {
    const id = window.localStorage.getItem(HAS_PASSKEY_KEY);
    try {
        return id ? fromB64Url(id) : undefined;
    } catch {
        return undefined;
    }
};

// A new passkey is made under the name its holder picked, so the password
// manager shows something they recognise. Until they have picked, making one
// stops here and the name is asked for.
let chosenLabel:
    | (PasskeyLabel & { account: string; display?: string; fresh?: boolean })
    | undefined;

const bytesHex = (bytes: Uint8Array) =>
    Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

/**
 * A new passkey is made on the vault's page: this page is left, and comes
 * back to `resume` with what the passkey unlocked. For a new account
 * (`isNew`) the vault also makes the account's vault and says its public
 * keys, which is all that creating the account needs.
 */
const newPasskey = async (resume: Resume, isNew: boolean): Promise<never> => {
    if (!chosenLabel) throw new Error("Enter a username first.");
    working("Creating your passkey", "Follow the prompt from your device.");
    return makePasskey(chosenLabel.account, { isNew, fresh: chosenLabel.fresh === true }, resume);
};

class NoPasskeyChosen extends Error {}

/**
 * One button signs a visitor up or in. `signIn` decides the mode from the
 * name: a name that is an account uses a passkey its holder already has
 * ("existing"); a free name on a browser that remembers no passkey is a new
 * user and gets a new passkey ("create").
 *
 * What is left for "auto" here is a browser that remembers a passkey (its
 * session lapsed; it was not signed out), which uses that passkey, and the
 * callers that take over an account by recovery or a key file:
 *
 * - The browser can look without a dialog: use a passkey if the device has
 *   one, otherwise create one.
 * - Otherwise ask the browser for an existing passkey first. If none is
 *   chosen, the button becomes "Create a passkey".
 *
 * A passkey is used in the vault's frame, or on the vault's page where the
 * browser will not let a frame; it is made on the vault's page. Where the
 * visitor is sent there this does not return: the page is loaded again
 * with what the passkey unlocked, and `resume` says what was being done.
 */
const obtainPasskey = async (
    mode: Mode,
    resume: Resume,
    credential?: Uint8Array,
    isNew = false,
): Promise<Unlocked> => {
    const account = chosenLabel?.account;
    if (mode === "create") return newPasskey(resume, isNew);
    if (mode === "existing") {
        // `credential` is the account's passkey if it is known; without
        // it the device offers the passkeys it has for this network.
        // (On the way to the secret key in the passkey's place, nothing is said of a passkey: no-passkey.ts.)
        working(...sendingWords(otherWayChosen()));
        return readPasskey(credential, resume, false, account);
    }
    const remembered = loadRememberedCredential();
    if (remembered) {
        working("Checking your passkey", "Follow the prompt from your device.");
        return readPasskey(remembered, resume, false, account);
    }
    if (await canLookUpSilently()) {
        working("Looking for your passkey");
        try {
            return await readPasskey(undefined, resume, true);
        } catch (e) {
            if (!(e instanceof Cancelled)) throw e;
        }
        return newPasskey(resume, isNew);
    }
    working("Checking for a passkey", "Follow the prompt from your device.");
    try {
        return await readPasskey(undefined, resume, false, account);
    } catch (e) {
        if (e instanceof Cancelled) throw new NoPasskeyChosen();
        throw e;
    }
};

// ------------------------------------------------------- the first screen

// The name typed on the first screen, and whether an account has it.
let wanted: { name: string } | undefined;
/** Whether an account of this name exists. */
const lookUpName = async (
    name: string,
): Promise<{ exists: boolean; problem?: string }> => {
    const res = await fetch(
        `${siblingOrigin("x-signup")}/check_name?name=${encodeURIComponent(name)}`,
    );
    if (!res.ok) throw new Error("Could not reach the network. Try again.");
    const reply = (await res.json()) as { ok?: boolean; problem?: string; taken?: boolean };
    // A node that does not say `taken` yet says it in words.
    const exists = reply.taken ?? reply.problem === "That name is taken.";
    return { exists, problem: reply.ok || exists ? undefined : reply.problem };
};

/** Reads the first screen. Nothing (and a notice) when it cannot go on. */
const readStart = async (): Promise<{ name: string } | undefined> => {
    const input = $<HTMLInputElement>("start-name");
    const name = cleanName(input.value);
    input.value = name;
    if (!name) {
        setNotice("Enter a username.");
        input.focus();
        return undefined;
    }
    if (!ANY_NAME_RULE.test(name)) {
        setNotice("Use lowercase letters, digits and single hyphens between them.");
        return undefined;
    }
    working("Checking that name");
    const found = await lookUpName(name);
    if (!found.exists) {
        // Logging in is for an account that exists. A name that is not one
        // is never turned into a sign-up here: an account starts with the
        // buttons under "New here?".
        renderWelcome();
        setNotice(await noSuchAccount(name));
        return undefined;
    }
    return { name };
};

const network = (session: GuestSession): Network => ({
    siblingOrigin,
    token: session.token,
});

/**
 * The passkey a sign-up made for `name` on this browser, where the sign-up
 * did not get to its end: the account may exist all the same, and that is
 * then its passkey.
 */
const madeFor = (name: string): Uint8Array | undefined => {
    const device = loadDevice();
    try {
        return device.pendingName === name && device.pendingMade ? fromB64Url(device.pendingMade) : undefined;
    } catch {
        return undefined;
    }
};

/**
 * `back`: the visitor was sent to the vault's page for the passkey and has
 * come back; what was typed on the first screen is in it, and the sign-in
 * carries on from where the passkey was asked for.
 * `pressedHere`: A PERSON PRESSED FOR THIS LOG-IN, in this document ("Log in"
 * with the name typed, "Other options", a row's "Log in as", the press on the
 * screen that says this device has no key, an arrival this page sent itself
 * to after a row's press). Left out where the page asks for the passkey by
 * itself. Only a pressed log-in tells the vault's own page that the account
 * is the person's choice for the app (once-more.ts `pressedLogIn`).
 * `first`: THE LOG-IN THAT FOLLOWS A NEW ACCOUNT'S FIRST TRANSACTION (activate-round.ts `enter`), with what the
 * passkey unlocked handed in as `back`. It is this log-in, line for line, but for three things. WHERE IT DOES NOT OPEN
 * THE ACCOUNT (the record as read once here does not show the passkey's keys, or it could not be read, or the guest
 * login was not made) NOTHING FAILED THAT A PERSON IS TO BE TOLD OF: `notShown` is called and the log-in ends there,
 * before anything is shown and before what the passkey unlocked is given up. (Something thrown after the account was
 * opened ends it with `notShown` too, and no notice; what the passkey unlocked was given up by then, as at every
 * log-in.) The screen that greets whoever was entered says no "back" (`goToDestination`). And `madeHere`: THE ACCOUNT
 * IS ONE THE PERSON MADE IN THIS SIGN-UP, by this page's own record of it (activate-round.ts `madeHere`, which says
 * what that record has to say). Such a log-in is their choice for the app as a pressed one is: it goes by the page's
 * one door for a choice. Where the record does not say so, nothing is told, as for any log-in nobody pressed for.
 */
const signIn = async (back?: Returned & { resume: { kind: "signin" } }, pressedHere = false, first?: { notShown: () => void; madeHere: boolean }) => {
    setNotice();
    let unlocked: Unlocked | undefined;
    try {
        const start = back ? { name: back.resume.name } : await readStart();
        if (!start) return;
        if (back) $<HTMLInputElement>("start-name").value = start.name;
        wanted = start;
        const name = start.name;
        // THE LOG-IN PRESSED ON THE SCREEN THAT SAYS THIS ACCOUNT'S KEYS WERE REPLACED (`showReplaced`; once-more.ts,
        // gofractally/psibase#3369). It is the person's word, as "Try again" is: the tab's notes of an app that sent
        // the visitor back go at the press, and once the passkey has opened the account the app's kept login is
        // given up before the app is entered (below). The word goes with the rest to the vault's page and back.
        const renewed = renewedLogIn(name, replacedShown, back?.resume);
        if (renewed && !back) forgetNotes(window.sessionStorage, NOTES);
        // WHETHER A PERSON PRESSED FOR THIS LOG-IN (once-more.ts `pressedLogIn`): said by the press in the document it
        // was made in, and, after the way to the vault's page and back, by the word the tab kept for that way and by
        // nothing else. A log-in this page asks for by itself is nobody's press.
        const pressed = pressedLogIn(pressedHere, back?.resume);
        // A new passkey is made under the name, so the password manager
        // shows it under something its holder recognises.
        chosenLabel = { account: name, name, displayName: name };
        // Each account has a passkey of its own. The account is signed in
        // to with its passkey: the one this browser knows opened it, or,
        // on a browser that does not know, whichever the visitor picks
        // from those they have (it is checked against the chain below). A
        // passkey is never created here.
        const resume: Resume = { kind: "signin", name, ...(renewed ? { renewed: true } : {}), ...(pressed ? { pressed: true } : {}) };
        if (back?.error) throw back.error;
        // (A row's press for a passkey is said to the vault's page only where it goes against what this browser's
        // record says of the account: device.ts `settleWayFor`.)
        if (!back) settleWayFor(name);
        unlocked = back?.unlocked ?? (await obtainPasskey("existing", resume, credentialFor(name) ?? madeFor(name)));
        working("Signing you in", "Checking your keys with the network.");
        // A sign-in that opens nothing leaves this browser as it was: with
        // the session it had, if it had one, and never with a session for
        // a passkey that proved nothing.
        const before = loadGuestSession();
        const putBack = () => (before ? saveGuestSession(before) : clearGuestSession());
        const session = await guestLogin(unlocked);
        saveGuestSession(session);
        // Which passkey this browser last used is noted only once it has
        // opened an account or is about to make one: a passkey that turns
        // out not to be the account's leaves nothing behind.
        // (A PASSKEY: a secret key typed in one's place is never noted as this browser's passkey. passkey-hint.ts.)
        const used = { credentialId: session.credentialId, byKey: unlocked.byKey };
        const rememberPasskey = () => notePasskeyUsed(window.localStorage, used);
        // The name that was typed is checked directly: this passkey is the
        // account's if it derives the account's key on the chain now. That
        // is the only test; the name a passkey carries is a label.
        let unusable = false;
        let opened = false;
        try {
            const result = await claimByName(network(session), unlocked, name);
            unusable = result === "not-usable";
            opened = result === "held";
        } catch (e) {
            console.warn("Could not check the account against the chain", e);
            if (first) return first.notShown();
            // Not checked, so nobody is entered. That this browser
            // lists the account says nothing about the passkey that
            // was just presented: the test is whether it derives the
            // account's key on the chain, and it could not be made.
            unlocked.wipe();
            putBack();
            renderWelcome();
            setNotice(
                `Could not check ${name} with the network, so nobody was signed in. Try again.`,
            );
            return;
        }
        if (first && !opened && !unusable) return first.notShown();
        // Which account the passkey says it is for, to name it if it was
        // the wrong one.
        const labelled = accountOfUserId(unlocked.userId, bytesHex(unlocked.chainId));

        unlocked.wipe();

        if (opened || unusable) rememberPasskey();

        if (opened) {
            // THE ONE GOOD END OF A KEY ROUND (key-again.ts `passkeyOpened`): the passkey derived the account's key
            // on the chain and the vault took it. The tab's mark for the account goes HERE, before anything is shown
            // or the tab is sent anywhere: the next key this device loses is asked for. (And a login in this
            // document that still finds no key is not answered by asking for the passkey again: `keyAgain`.)
            passkeyOpened(window.sessionStorage, name);
            openedHere = name;
            // Theirs: signed in, and this app is entered as it. They named
            // the account and proved it is theirs, so they are not then
            // asked which account to continue as. Only a visit that came
            // for something else (the manage step, or recovering or
            // importing an account) goes on to that.
            setCurrent(name);
            // (Logged in to again, with its passkey: the account is no longer one that was signed out here.)
            markSignedOut(name, false);
            const intent = query.get("intent");
            if (step === "manage" || (accountStep && intent && intent !== "login")) {
                const kept = new URLSearchParams(window.location.search);
                kept.delete("failed");
                window.location.replace(`${window.location.pathname}?${kept}`);
                return;
            }
            rememberChoice(destination.app, name);
            // (The keys were replaced and the passkey has just renewed this browser's: what the app holds, or just
            // refused, is not handed to it again. host:login makes a login now only once the kept one is given up.)
            if (renewed) await logoutFor(destination.app).catch((e) => console.warn(e));
            if (query.get("again") === "1" || query.get("again") === "replaced") {
                // Sent here because something in the app needed the
                // account's signature and the vault had no key for it. That
                // was not sent, and the app's page cannot carry it on by
                // itself (it is loaded anew): the visitor is told to do it
                // again, as after a locked vault was unlocked.
                const host = `${destination.app}.${rootName}`;
                $("done-detail").textContent =
                    query.get("again") === "replaced"
                        ? `${name}'s signing key was changed on another device, so this browser asked for your passkey and now has the new key. What you were doing on ${host} was not sent. Go back and do it again: your passkey will not be asked for.`
                        : `${name} is signed in on this browser again. What you were doing on ${host} was not sent, because this browser did not have ${name}'s present signing key. Go back and do it again: your passkey will not be asked for.`;
                const back = $<HTMLButtonElement>("done-go");
                back.textContent = `Back to ${host}`;
                back.hidden = false;
                show("done");
                await new Promise<void>((resolve) => (back.onclick = () => resolve()));
                back.hidden = true;
                await goToDestination(session, false);
                return;
            }
            // THE VISITOR PRESSED FOR THIS LOG-IN on the way to this app (`pressed`: they typed the name and pressed
            // "Log in", or pressed the account's row, or the press on the screen that says this device has no key):
            // where the app is entered as that account, the vault's own page is told it was their choice.
            // NOT WHERE THIS PAGE ASKED FOR THE PASSKEY BY ITSELF (the dock's key round, an arrival nobody pressed
            // for): nobody chose anything for the app then. Nothing is told, and the vault's own page, where the
            // round goes by it, asks what it asks.
            // BY THE PAGE'S ONE DOOR FOR A CHOICE (passkey.ts `personChose`; gofractally/psibase#3452), which FIRST
            // DROPS THE STANDING NOTE THAT THE DOCK WAS LEFT where the choice is for the dock: the dock's page names
            // the account before the frame under it has entered, and a tab that left then never reached that frame's
            // drop. A log-in nobody pressed for drops nothing here: the frame's drop is the one for that road.
            // (AN ACCOUNT THE PERSON MADE IN THIS SIGN-UP, `first.madeHere`, is their choice too: the same door.)
            if ((pressed || first?.madeHere) && accountFor(destination.app) === name) await personChose(destination.app, name, isQuiet);
            await goToDestination(session, true, !!first);
            return;
        }
        if (unusable) {
            // Theirs, but paused or frozen: the manage step says what can
            // be done.
            go("manage", { account: name });
            return;
        }
        // An account, but not one these keys open.
        putBack();
        renderWelcome();
        if (unlocked.passwordUsed) {
            // The password is half of the keys: a wrong one derives
            // keys that match nothing. It is asked for again, on the
            // vault's page, at the next try.
            // (BEFORE WHAT THE PASSKEY'S LABEL SAYS, below, and never after it: a passkey carried over from the
            // network that was at this address before may be the one that made this very name here. Its label
            // still names the old chain, and with a wrong password the true sentence is this one. not-opened.ts.)
            setNotice(
                `That password does not open ${name} with this passkey. Check the entry for ${name} in your password manager.`,
            );
            return;
        }
        // The passkey that was made for this very name at sign-up, on
        // this chain, and the account's keys are not its: the name
        // went to somebody else before the account was made, or the
        // account was recovered since with a new passkey. It can never
        // open the account again. A password manager that lists it
        // beside the one that does gives nothing to tell the two
        // apart, so it is taken out where the browser can. Only with
        // the account's record in hand: no record yet could be the
        // visitor's own creation still on its way. (A passkey that
        // needs its password never gets here; the wrong password is
        // the likelier reason, above.)
        // (NEVER a passkey whose label names another chain: not-opened.ts `ownPasskeyOfName`.)
        if (ownPasskeyOfName(name, labelled)) {
            const record = await fetchRecord(siblingOrigin("auth-sig"), name, session.token).catch(
                () => undefined,
            );
            if (record) {
                const removed =
                    (await canDiscardPasskey()) &&
                    (await discardPasskey(session.credentialId).then(
                        () => true,
                        () => false,
                    ));
                if (window.localStorage.getItem(HAS_PASSKEY_KEY) === session.credentialId) {
                    forgetPasskeyHint();
                }
                setNotice(
                    `That passkey was made for ${name}, but it does not open ${name} any more` +
                        (removed
                            ? ", so your password manager was told to remove it."
                            : "; you can delete it from your password manager.") +
                        ` If you have another passkey for ${name}, choose that one.`,
                );
                offerOwnAccount(name);
                return;
            }
        }
        // The device offered every passkey it has for this site and
        // another account's was picked: say whose, so the right one
        // can be picked. (Or one made for this name on the network that was at this address before: said as
        // that, not-opened.ts. Where the account's secret key was typed in a passkey's place, the sentence names
        // the key, and nothing is said of a passkey: not-its-key.ts.)
        setNotice(notItsKeyNotice(name, used.byKey, labelled));
        offerOwnAccount(name);
    } catch (e) {
        if (first) return first.notShown();
        unlocked?.wipe();
        if (e instanceof Unsupported) {
            $("unsupported-detail").textContent = e.message;
            show("unsupported");
            return;
        }
        renderWelcome();
        if (e instanceof NoPasskeyChosen) {
            // The browser found nothing to use, or the visitor closed its dialog.
            if (wanted) {
                // (Only what this browser knows of the account is said: no-passkey.ts, by device.ts `wayBackHere`.)
                setNotice(noPasskeyNotice(wanted.name, wayBackHere(wanted.name)));
                offerOwnAccount(wanted.name);
                return;
            }
        }
        if (e instanceof Cancelled && wanted) {
            // No passkey was used for a name that is an account: say what
            // it needs, and how someone whose account it is can go on.
            // ("Needs the passkey it was created with" ONLY where this browser knows a passkey of the account; for
            // a name it knows nothing of, where an account made with a secret key signs in; for one whose key was
            // brought in from a key file, that: no-passkey.ts, by device.ts `wayBackHere`.)
            setNotice(noPasskeyNotice(wanted.name, wayBackHere(wanted.name)));
            offerOwnAccount(wanted.name);
            return;
        }
        // The welcome already offers a different passkey to someone who
        // backed out of this one.
        if (e instanceof Cancelled && loadRememberedCredential()) return;
        setNotice(describeFailure(e));
    }
};

// The two ways on for someone whose account a name is although no passkey
// of theirs opens it: recover it through its recovery partner, or sign in
// with the account's own key. (Awaiting the owner's word on the wording,
// #2275.) Both need a passkey to bring the account to: the one this browser
// has, or a new one made under that name.
const offerOwnAccount = (name: string) =>
    setBelow(
        "Is it yours?",
        { label: "Recover it", run: () => void takeOverWith(name, "recover") },
        { label: "Sign in with a key file", run: () => void takeOverWith(name, "import") },
    );

/**
 * THE ADMIN PAGE'S REQUEST, for a visitor who is not signed in here (handover-request.ts): a screen of its own,
 * who asked, and TWO BUTTONS. Nothing is asked of the device before a press: "Make a passkey for <account>" makes
 * one (what the admin page sent the person here for), "Use a passkey I already have" asks the device for one.
 * `after`: a press that came to nothing: said, and the making offered again as "Try again".
 */
const offerHandover = (account: string, after?: { making: boolean; said?: string }) => {
    const words = handoverWords(account, rootHost());
    document.title = `${words.make} · ${rootName}`;
    $("handover-title").textContent = words.title;
    $("handover-detail").textContent = words.detail;
    $("handover-returns").textContent = words.returns;
    const notice = $("handover-notice");
    notice.textContent = after ? (after.said ?? (after.making ? words.notMade : words.notUsed)) : "";
    notice.hidden = !after;
    const make = $<HTMLButtonElement>("handover-make");
    make.textContent = after?.making ? words.again : words.make;
    make.onclick = () => {
        noteMaking(window.sessionStorage, true);
        void takeOverWith(account, "recover");
    };
    const use = $<HTMLButtonElement>("handover-use");
    use.textContent = words.use;
    use.onclick = () => {
        noteMaking(window.sessionStorage, false);
        void takeOverWith(account, "recover");
    };
    show("handover");
};

const takeOverWith = async (
    name: string,
    intent: "recover" | "import",
    back?: Returned,
) => {
    setNotice();
    let unlocked: Unlocked | undefined;
    let handing = false;
    try {
        const resume: Resume = { kind: "takeover", name, intent };
        // Recovering an account is for someone whose passkey for it is
        // gone: a new passkey is made for the account, one that replaces
        // no other (`fresh`), and the recovery installs its keys. A key
        // file needs no passkey of the account's: the passkey this browser
        // last used gives the session, and one is made only if there is none.
        chosenLabel = { account: name, name, displayName: name, fresh: true };
        // FOR THE ADMIN PAGE'S REQUEST (handover-request.ts) THE PERSON CHOSE, on the hand-over's screen: a passkey
        // is made, or the device is asked for one it has. A press that comes to nothing, here or on the vault's
        // page, stays on that screen, where it can be made again.
        handing = intent === "recover" && !!keptRequest(window.sessionStorage, name, Date.now(), window.location.protocol, rootHost());
        const making = handing && isMaking(window.sessionStorage);
        const none = (e: unknown) => e instanceof Cancelled || e instanceof NoPasskeyChosen;
        if (back?.unlocked) {
            unlocked = back.unlocked;
        } else if (handing) {
            if (back?.error && !none(back.error)) throw back.error;
            if (back?.error) return offerHandover(name, { making });
            try {
                // (To use one: whichever the device offers for the network; none that this browser remembers is named to it.)
                unlocked = making ? await newPasskey(resume, false) : await obtainPasskey("existing", resume);
            } catch (e) {
                if (!none(e)) throw e;
                return offerHandover(name, { making });
            }
        } else if (intent === "recover") {
            if (back?.error) throw back.error;
            unlocked = await newPasskey(resume, false);
        } else {
            if (back?.error) throw back.error;
            try {
                unlocked = await obtainPasskey("auto", resume);
            } catch (e) {
                if (!(e instanceof NoPasskeyChosen)) throw e;
                unlocked = await newPasskey(resume, false);
            }
        }
        working("Signing you in", "Checking your keys with the network.");
        const session = await guestLogin(unlocked);
        saveGuestSession(session);
        // (Which passkey this browser last used; nothing for a secret key typed in a passkey's place: passkey-hint.ts.)
        notePasskeyUsed(window.localStorage, { credentialId: session.credentialId, byKey: unlocked.byKey });
        // (THE ADMIN PAGE'S REQUEST: what the passkey unlocked at this press stays with the vault for the step that
        // follows, which reads the account's public keys from it and gives it up: the passkey is not asked for a
        // second time. account.ts `showHandedKeys`. The vault keeps it ten minutes at most.)
        if (handing) unlocked.kept = true;
        unlocked.wipe();
        // (THE ADMIN PAGE'S REQUEST goes on WHERE THE PAGE STANDS: `toTakeoverStep`. Any other goes by the step's address.)
        if (handing) return void toTakeoverStep(session, intent, name).catch((e) => console.error(e));
        go("account", { intent, account: name });
    } catch (e) {
        unlocked?.wipe();
        if (e instanceof Unsupported) {
            $("unsupported-detail").textContent = e.message;
            show("unsupported");
            return;
        }
        // (The admin page's request: whatever went wrong is said on its own screen, where the press can be made again.)
        if (handing) return offerHandover(name, { making: isMaking(window.sessionStorage), said: describeFailure(e) });
        renderWelcome();
        setNotice(describeFailure(e));
    }
};

// What a passkey unlocked on the vault's page, for an owner action on one
// of this page's steps (see `unlock` below).
let returnedForUnlock: Unlocked | undefined;
// And what it was for, where the step carries that on by itself.
let returnedAction: Carried | undefined;
// How the accounts' list is shown again with something said above it, once that step has begun (manage.ts).
let listAgain: ((say: string) => Promise<void>) | undefined;
// And what it is to say when it has: a sign-out stopped before the step had begun.
let listSays: string | undefined;

const bytesToB64Url = (bytes: Uint8Array) =>
    btoa(String.fromCharCode(...bytes))
        .replace(/\+/g, "-")
        .replace(/\//g, "_")
        .replace(/=+$/, "");

const pageContext = (session: GuestSession): PageContext => ({
    session,
    app: destination.app,
    path: destination.path,
    rootName,
    net: network(session),
    $,
    show,
    working,
    carried: () => {
        const action = returnedAction;
        returnedAction = undefined;
        return action;
    },
    unlock: async (why, detail, account, carry) => {
        working(why, detail);
        // The account's own passkey where this browser knows it; otherwise
        // the one last signed in with, which is the one an account is
        // being moved to when it is recovered or converted.
        const known = account ? credentialFor(account) : undefined;
        // AN ACCOUNT THAT SIGNS IN HERE WITH ITS SECRET KEY has no passkey to be asked for by its id, and the
        // passkey this browser last used is another account's: the vault's page is asked for the key in the
        // passkey's place (device.ts `chooseWayFor`), and no passkey is named to the device.
        const byKey = !!account && signsInHere(account) === "key";
        const wantedId = known ?? (byKey ? undefined : loadRememberedCredential());
        // The visitor was sent to the vault's page for this (the browser
        // would not let the frame ask, or the passkey works with a
        // password) and chose the action again: what the passkey unlocked
        // there is used, once, if it is the passkey that is wanted.
        let unlocked = returnedForUnlock;
        returnedForUnlock = undefined;
        if (unlocked && wantedId && unlocked.credentialId !== bytesToB64Url(wantedId)) {
            unlocked.wipe();
            unlocked = undefined;
        }
        if (!unlocked) {
            // (The way is said for this visit, by the account's record: the key for a key account, the passkey otherwise.)
            if (account) chooseWayFor(account);
            unlocked = await readPasskey(wantedId, { kind: "unlock", action: carry }, false, account);
        }
        // (A key account's own key is known by the id the vault gives that key, which its record holds: the same
        // key typed again is the account's, whoever this browser's session is of. device.ts `openedHereBy`.)
        const itsOwn = !!known || (!!account && openedHereBy(account, unlocked));
        if (!itsOwn && unlocked.guest.publicKey !== session.publicKey) {
            const typed = unlocked.byKey;
            unlocked.wipe();
            throw new Error(
                typed
                    ? "That is a different secret key from the one you signed in with."
                    : "That is a different passkey from the one you signed in with.",
            );
        }
        return unlocked;
    },
    signupOptions: async () =>
        (await signupProviders()).map((provider) => ({
            label: providerButtonLabel(provider),
            start: () => startSignup(provider, true),
        })),
    // `signedIn`: the account step has just signed the visitor in as the account they made,
    // recovered or brought in there (account.ts): their act, which the vault's page is told of.
    // (By the page's one door for a choice, which first drops the note that the dock was left: `personChose`.)
    enterApp: async (account, signedIn) => {
        if (signedIn && account) await personChose(destination.app, account, isQuiet);
        await enterApp(session, account, signedIn);
    },
    isCancelled: (e) => e instanceof Cancelled,
    logIn: async (account, other = false) => {
        // (Each press says which way it is: the passkey, or the key in its place. passkey.ts `chooseOtherWay`. And that it is A PRESS, the person's: `signIn`.)
        chooseOtherWay(other);
        renderWelcome();
        $<HTMLInputElement>("start-name").value = account;
        await signIn(undefined, true);
    },
    go,
    listed: (redraw) => {
        listAgain = redraw;
        const say = listSays;
        listSays = undefined;
        if (say) void redraw(say);
    },
    quiet: isQuiet,
});

// Which network this browser's sign-in data belongs to. Accounts, the
// account chosen for each app and the session are facts about one chain. A
// node that is started again on a new chain keeps its address, so what this
// browser remembered would otherwise be offered for accounts that no longer
// exist.

// THE SWITCH (network-record.ts `settleSwitch`): a DIFFERENT chain recorded, and only then (no record is not another
// network; it is recorded and nothing is forgotten). What goes is the session: this page's part, below, and the
// host's own (its records of its own running and of who was here). NOTHING THE APPS SAVED ON THIS DEVICE IS ERASED:
// it is filed by chain id, is never read on another chain, and erasing it is the person's own act.
// (`networkSwitch.changed`: whether any settling of this load found another chain; the load settles it twice where
// an arrival waited, `begin`.)
const networkSwitch = networkOfLoad({
    // (This browser's storage, reached when the switch is settled and not before.)
    record: { getItem: (key) => window.localStorage.getItem(key), setItem: (key, value) => window.localStorage.setItem(key, value) },
    key: NETWORK_KEY,
    chainId: fetchChainId,
    signIn: () => {
        // Everything this browser remembered about accounts is about
        // another chain and goes. The passkey is not about any chain: it
        // still works and derives new keys here. So when the chain was
        // started again, the passkey stays remembered and is used for the
        // next sign-up instead of a second one being made, and the name its
        // holder went by is kept as a suggestion (`verifyRemembered` offers
        // it only if it is free on this chain).
        const before = loadDevice();
        const went = before.current ?? before.pendingName;
        const carry = !!window.localStorage.getItem(HAS_PASSKEY_KEY);
        clearDevice();
        if (carry) carryPasskey(went && NAME_RULE.test(went) && !went.endsWith("-") ? went : undefined);
        clearGuestSession();
        window.localStorage.removeItem(WHO_KEY);
        window.localStorage.removeItem(APPS_KEY);
    },
});
const forgetOtherNetwork = () => networkSwitch.settle();

/**
 * Checks what this browser remembers against the chain before any of it is
 * shown, and forgets what the chain does not bear out.
 *
 * - A remembered account that no longer exists is dropped.
 * - A remembered passkey with no account and no name picked for one is
 *   what a sign-out leaves on a browser that last ran an older version of
 *   this page (and what a chain started again leaves): forgotten, so the
 *   next name typed is a new user.
 * - If the chain cannot be asked, nothing remembered is shown.
 */
const verifyRemembered = async () => {
    verifiedHolder = {};
    window.localStorage.removeItem(WHO_KEY);
    if (!window.localStorage.getItem(HAS_PASSKEY_KEY)) return;
    const remembersSomeone = () => {
        const device = loadDevice();
        return device.accounts.length > 0 || !!device.pendingName || !!device.carriedPasskey;
    };
    if (remembersSomeone()) {
        try {
            for (const account of loadDevice().accounts) {
                if (!(await lookUpName(account.name)).exists) dropFromDevice(account.name);
            }
            // A name with no account yet is offered only while it can
            // still be had.
            const picked = loadDevice().pendingName;
            if (picked && loadDevice().accounts.length === 0) {
                const found = await lookUpName(picked);
                if (found.exists || found.problem) dropPendingName();
            }
        } catch {
            return; // Not confirmed, so not shown.
        }
    }
    if (!remembersSomeone()) {
        clearDevice();
        forgetPasskeyHint();
        return;
    }
    verifiedHolder = currentHolder();
};

const start = async () => {
    // IN THE DOCK'S FRAME, THIS PAGE IS ITS MANAGE STEP AND NOTHING ELSE (in-dock.ts): any other step is asked in a
    // tab of its own, where the address bar says who asks. Nothing of it is shown or done here.
    // (Hidden there, as every framed step is: in-dock.ts `keysOpened`.)
    if (inDock && step !== "manage") return leave(window.location.href, true);
    if (inDock) {
        // NOTHING OF THE MANAGE STEP IS DRAWN OR READ UNTIL THE DOCK SAYS IT OPENED THIS FRAME AS ITS KEYS VIEW. In
        // an app's slot that loaded this address by itself that is never said, and this page stays blank for good.
        // AND ONLY WHERE THE KEYS ARE IN THIS FRAME (keys-here.ts: the sign-in pages' own storage, with a session
        // and the list of accounts). Where they are not (a browser that keeps a frame's storage apart; a session
        // that ran out) this page stays blank too, the dock is told, and nothing below runs: gofractally/psibase#3338.
        await keysOpened(keysFacts);
        document.body.dataset.layout = "dock";
    }
    $("network").textContent = rootName;
    // The network's name is the way home from any step of this page.
    $<HTMLAnchorElement>("network").href = `${window.location.protocol}//${root}/`;
    // A BROWSER THAT CANNOT GIVE A PERSON'S TABS ONE HOST (no SharedWorker: ../host/one-host.ts; gofractally/psibase#3352)
    // IS TOLD SO HERE, on the screen this page has for a browser it cannot sign in, AND NOTHING ELSE OF THE PAGE RUNS
    // (`begin`): no account is taken up, no round goes on, no passkey is asked for. The supervisor's frame under an
    // app's page asks the same function, and makes no host there for an account (host/frame.ts `makeHost`).
    await signInOrRefuse(globalThis, {
        refuse: (words) => {
            $("unsupported-detail").textContent = words;
            show("unsupported");
        },
        goOn: begin,
    });
};

/** The page's start proper: everything of it that takes up an account, goes on with a round or leads to a passkey. */
const begin = async () => {
    // An account made on the vault's own page, which came by none of these pages: taken up, and the passkey's guest login exchanged here (arrived-list.ts).
    // (Which network this browser's records are about is settled first: an arrival is not among what that forgets.)
    if (window.top === window) arrivedNow = await settleArrivals(`${siblingOrigin("transact")}/guest-login`, forgetOtherNetwork);
    // This load is the round's last step and has already left for the app (last-step.ts).
    if (submitting) return;
    // THE APP THE ADDRESS NAMES IS ONE OF THE NODE'S OWN SERVICES, OR ONE OF THEM ANSWERS FOR IT (node-own.ts;
    // gofractally/psibase#3386): said, AND NOTHING BELOW RUNS. No round goes on for it, no account is shown to press,
    // no choice is recorded, no log-in is signed and no host is asked to take or end a session.
    {
        const notAnApp = await refusedName(destination, nodeOwnAnswers);
        if (notAnApp) return showNotAnApp(notAnApp);
    }
    // Apps the visitor logged out of on the app's own page, where the supervisor's frame there could not write this
    // page's records (a browser that keeps a framed origin's storage apart: left-list.ts): taken up before anything
    // is decided for an app, so that none of them is entered again by itself.
    // (The key store's part of each follows below, once the plugins can be called: `leftElsewhere`.)
    // (And the accounts that signed out of the dock there: each stays listed, and its passkey is what gets back in;
    // every app this record says is entered as one of them is left with it, the dock's sign-out being the person's.)
    // (And the accounts whose key the vault did not say it forgot when they signed out of the dock: each is named so
    // in this page's record, `stands`; gofractally/psibase#3400.)
    const leftElsewhere = window.top === window ? takeUpLeft({ entered: appsEnteredAs, leave: (app) => rememberChoice(app, undefined), mark: (account) => markSignedOut(account, true), stands: (account) => markKeyStands(account, true) }) : [];
    // THE VAULT IS ASKED AGAIN, BY ITSELF, TO FORGET THE KEY OF EACH ACCOUNT NAMED SO (key-stands.ts `retryAtStart`;
    // gofractally/psibase#3400): from this load's note or an earlier load's, once for the load, all at once. The
    // person pressed "Sign out" in the dock; that press is the word for it, and this finishes it. Each account the
    // vault says it forgot is named no longer. NOTHING OF THE PAGE WAITS FOR IT HERE: only the dock's own "Log out"
    // arrival does (below), and a key of such an account stored on this page (device.ts `keyForgets.storing`). A
    // page in a frame takes no note up and asks nothing (the vault's frame answers no such request under a framed
    // page). Whatever the page goes on to show, and whoever the dock is entered as, the vault is asked.
    const { began: keyStoodAtStart, left: keyRetried } = retryAtStart(keyForgets, window.top === window, keyStandsAccounts());
    // (Noted now: the round may leave this page before anything asks. See `isQuiet`.)
    isQuiet();
    // Sent round once more by the app's entering page (the vault's frame
    // there had no key and nothing that opened): that is not the app
    // refusing a sign-in, which the marks below would take it for.
    if (enteringAgain()) {
        window.sessionStorage.removeItem(BOUNCE_KEY);
        window.sessionStorage.removeItem(RETRY_KEY);
    }
    // Back from the vault's own page on the way into the app: the session
    // is handed over, and nothing else of this page runs.
    if (await resumeHandOver()) return;
    // "step=vault": the account's passkey for its vault. That is the
    // vault's own page now; links that still come here are sent on.
    if (step === "vault") {
        // (With its account and its way back, and nothing else of this address; and the account's secret key in the
        // passkey's place where it signs in here with that: device.ts `vaultStepSentOn`.)
        window.location.replace(`${siblingOrigin("vault")}/passkey.html?${new URLSearchParams(vaultStepSentOn(query))}`);
        return;
    }
    // A CALL IN AN APP NEEDED THE ACCOUNT'S SIGNATURE AND THIS DEVICE COULD NOT GIVE IT (vault-locked.ts), and the
    // tab was sent here: by the app's page, on the word of the supervisor's frame under it, or by the dock, which
    // says the cause in the address. What the page does with that is one rule (key-again.ts `keyRound`):
    //   - THE VAULT IS LOCKED: the visitor goes on to the vault's page, which unlocks it with the passkey, and from
    //     there back to the page they were on.
    //   - THE VAULT KEEPS NO KEY THE NETWORK TAKES (none, or the one from before the account's signing key was
    //     replaced on another device): the account is logged in to again with its passkey, which makes the vault
    //     take its present key, and the visitor is told that what they were doing was not sent. BY ITSELF ONLY
    //     ONCE FOR ONE KEY: where the page does not ask, it says so below (`noKey`), with the press that asks.
    // (Not on a load that is the tab's way back from the vault's page with a passkey: what was begun there goes on.)
    let noKey: string | undefined;
    /** What that rule made of this arrival; nothing: it was not asked. (Read again further down, as what the arrival says of itself: arrival-does.ts `causeOf`.) */
    let keyRoundDid: KeyRound["does"] | undefined;
    if (query.has("refresh") && !query.has("pk_state")) {
        // (The page the visitor was on: with no app in the address, or a text that is no name, the dock's, as the rest
        // of this page reads it. So `app` is a name here whatever the link wrote, and there is always a place for the
        // vault's unlock page to send the visitor back to: this host for its own name, the app's host for any other.)
        const { app, path } = arrivedFrom(query, destination);
        const pathOk = path.startsWith("/") && !path.startsWith("//") && !path.includes("\\");
        const origin = app === "supervisor" ? window.location.origin : siblingOrigin(app);
        const round = await keyRound({
            dock: isDockRound(query, destination.app),
            why: whyOf(query),
            locked: takeVaultLocked,
            missing: takeKeyMissing,
            isName: (name) => ANY_NAME_RULE.test(name),
            recorded: accountFor(destination.app) || undefined,
            // IN A BROWSER THAT KEEPS THE VAULT'S STORAGE APART UNDER EACH APP, "no key" under an app's pages first
            // of all means that those pages were not given the account's keys yet (or the copy there was dropped).
            // That takes no passkey: the visitor goes to the app's entering page, which starts the way in again
            // with a request of the vault's frame there, and the vault's own page places the keys. (If the key the
            // vault has is not the one the network takes, it is the vault's own page that finds that out, from the
            // chain, and asks for the passkey there.)
            apart: async () => app !== "supervisor" && !(await vaultSharesStorage()),
            // (With a request already in the address — the vault's frame under the app's page made one and the
            // page passed it on — the entering page is not needed to get one: this page goes on as for anyone who
            // is signed in, and the request goes with the visitor to the vault's own page.)
            withRequest: fromEnteringPage(),
            tab: window.sessionStorage,
            // (Asked only where this page is signed in: without a session of its own it cannot ask for the
            // account's passkey by itself, so it does not, and the tab's mark is not written for a round that was
            // never made. The visit ends on the first screen, as it does for anyone who is not signed in here.)
            keyNow: loadGuestSession() ? keyNow : async () => undefined,
        });
        keyRoundDid = round.does;
        if (round.does === "unlock") {
            window.location.replace(
                `${siblingOrigin("vault")}/passkey.html?${new URLSearchParams(
                    // (The account's secret key in the passkey's place where it signs in here with that: `withWayFor`.)
                    withWayFor(round.account, {
                        do: "vault",
                        account: round.account,
                        // What they were doing was not sent, and the page
                        // they go back to starts afresh: the vault's page
                        // says so before it sends them back.
                        again: "1",
                        return: `${origin}${pathOk ? path : "/"}`,
                    }),
                )}`,
            );
            return;
        }
        if (round.does === "enter-anew") {
            window.location.replace(`${siblingOrigin(app)}/common/enter?${new URLSearchParams({ path: pathOk ? path : "/" })}`);
            return;
        }
        if (round.does === "passkey") {
            await toRelogin(round.account);
            return;
        }
        // (`placing`: nothing to log in to again, the keys are placed on the way back in. `ordinary`: nothing of a key.)
        if (round.does === "says") noKey = round.account;
    }
    // AN ENROLLMENT'S ROUND (enroll-round.ts): the dock sent the tab here to have a passkey and a vault made for a new
    // name, or the tab is back from the vault's page with that. FROM HERE ON the round's step is all that runs for
    // such an address, and it ends by sending the tab back to the dock: the step shows nothing of this page and signs
    // nobody in. (What stands above has run by then, as for any address: an account that arrived on the vault's own
    // page is taken up, the apps left elsewhere are, and the vault may be asked again to forget a key. And a load
    // that left above never comes here: a round's last step, an address whose app is one of the node's own services,
    // a hand-over that is resumed, `step=vault`, a key's round that sent the tab on.) Only in a tab of its own.
    if (query.has("enroll") && window.top === window) {
        const back = await takeReturn();
        await forgetOtherNetwork();
        return enrollStep(enrollNamed(query), back, {
            going: { app: destination.app, path: destination.path },
            note: () => takeNote(window.localStorage, Date.now()),
            // (An outcome this origin keeps for the name that says a vault was made, before the visitor is sent on.)
            end: (name) => endOutcomeFor(window.localStorage, name),
            // (The app the note named goes with the tab's own record of the visit, and into no address.)
            make: ({ name, word, app }) => makePasskey(name, { isNew: true, fresh: false }, { kind: "enroll", name, word, app }),
            // (The new passkey's own session, as a sign-up's is made: `guestLogin`. It is the one thing this page
            // hands the frame under the dock beside the outcome, which carries the new account's two public keys.)
            session: async (unlocked) => saveGuestSession(await guestLogin(unlocked)),
            keep: (outcome) => keepOutcome(window.localStorage, outcome),
            home: async () => window.location.replace(`${await resolveAppOrigin(destination.app)}${destination.path}`),
        });
    }
    // Back from the vault's page, where a passkey was made or used: the
    // log-in goes on from here, and what it needs is started at once.
    if (query.has("pk_state") && query.has("pk")) warmForLogIn();
    // (What the passkey unlocked is asked of the vault's frame while the
    // rest of this page's start goes on; it is waited for where it is used.)
    const returning = takeReturn();
    await forgetOtherNetwork();
    // The manage step has more to show than a sign-in card holds.
    // (On its way to the dock's frame and back, it looks as it does there.)
    if (step === "manage" && !inDock) document.body.dataset.layout = fromDock() ? "dock" : "wide";

    if (!window.PublicKeyCredential || !navigator.credentials) {
        $("unsupported-detail").textContent =
            "Signing in here uses a passkey, and this browser doesn't offer them.";
        show("unsupported");
        return;
    }

    const startName = $<HTMLInputElement>("start-name");
    const onNameChange = () => {
        // What a password manager filled in is corrected where it stands.
        if (/\s\+\d+$/.test(startName.value)) startName.value = cleanName(startName.value);
        void labelButtonForName(300);
    };
    startName.addEventListener("input", onNameChange);
    startName.addEventListener("change", onNameChange);
    // THE KEYS OF `account` WERE REPLACED, AND THIS BROWSER'S ARE THE OLD ONES: said on the first screen, with the
    // account's name filled in and its passkey offered. ONE SCREEN FOR THE STATE, whoever found it: the accounts
    // (sent here with `why=replaced`), the page an app sent the visitor straight back to (once-more.ts), and the
    // dock's quiet round at an app's place (quiet-entry.ts rule 7, sent here the accounts' way). The log-in pressed
    // on it is noted as such (`signIn`).
    // (The sentence names what that log-in asks for: the secret key of an account that signs in here with its key,
    // the key file of one whose key was brought in from a key file, the passkey of every other. once-more.ts
    // `replacedWords`, by device.ts `wayBackHere`.)
    const showReplaced = (account: string) => {
        replacedShown = account;
        renderWelcome();
        startName.value = account;
        onNameChange();
        $("lede").textContent = replacedWords(account, wayBackHere(account));
    };

    $("start-form").addEventListener("submit", (e) => {
        e.preventDefault();
        // "Log in" names no way: the passkey, as ever; BUT FOR A NAME THIS BROWSER'S RECORD SAYS SIGNS IN HERE WITH
        // ITS SECRET KEY, the key, on the vault's page, with no passkey asked for first (device.ts `chooseWayFor`;
        // gofractally/psibase#3310). The name as `readStart` reads it.
        // AND FOR A NAME WHOSE KEY WAS BROUGHT IN HERE FROM A KEY FILE, the form for a key file, with the name filled
        // in (`toKeyFile`; gofractally/psibase#3409): it has no passkey to be asked for.
        const name = cleanName(startName.value);
        if (chooseWayFor(name) === "key-file") return toKeyFile(name);
        // (The form's own press: the person's. `signIn`.)
        void signIn(undefined, true);
    });
    // "Other options": the same log-in, for the same name, with the account's secret key in place of its passkey.
    // The key is asked for on the vault's page (passkey.ts `chooseOtherWay`); nothing of it is typed here.
    $("start-other").addEventListener("click", () => {
        chooseOtherWay();
        void signIn(undefined, true);
    });

    // Find where the app is served today before doing anything for it. A
    // name can redirect: a renamed network or a moved app leaves its old
    // name redirecting to the new one, and the network's bare name is sent
    // on to its front page. Signing an account in to a name that only
    // redirects fails, because a browser does not follow a redirect on a
    // cross-origin preflight.
    // (ASKED AND WRITTEN BY destination.ts `takeServed`: nothing where this page does not act for the destination, or
    // where the host that answered has no app's name.)
    const served = await takeServed(destination);
    if (served !== undefined) servedAt = served;

    let session = loadGuestSession();
    // (Apps that were logged out of on their own pages, where this page's key store did not hear of it: left-list.ts.)
    // (And each one's host is told to drop its session whatever this page's key store knew of it, as on the press
    // of "Log out" below: an app the dock's sign-out left for this page to end, or could not end itself. One whose
    // host kept its session is noted again for the next sign-in page: left-list.ts `endLeft`.)
    await endLeft(leftElsewhere, { logout: session ? logoutFor : undefined, drop: async (app) => dropHostSession(await resolveAppOrigin(app)) });
    // (And THIS HOST'S OWN session, where this page's key store still has it as an account the record marks as signed
    // out: the frame that signed it out was kept apart from this key store, or did not end this host's. `endOwn`.)
    if (session && window.top === window)
        await endOwn({ signedOut: signedOutAccounts, entered: enteredHereAs, logout: () => logoutFor(SUPERVISOR_APP) }).catch((e) => console.warn("sign-in: this host's own session was not ended:", e));
    // A session with no account behind it is a sign-up in progress, or it
    // is left over: a sign-up that was abandoned, a passkey that turned out
    // not to be the account's, an earlier version of this page. Only the
    // first goes on, and it is known by having both the name that was
    // picked and the passkey that was made for it (or by being an account
    // that is being recovered or brought in with its key). Anything else
    // starts on the first screen, like a stranger: a name, then a passkey
    // made for that name. Without this the visitor was asked to show they
    // are a person before saying who, and then for "a passkey", of which
    // the device offered every one it had.
    if (session) {
        const device = loadDevice();
        const intent = query.get("intent");
        const takingOver = step === "account" && (intent === "recover" || intent === "import");
        if (!device.accounts.length && !takingOver) {
            // (KEPT IN THIS BROWSER, and used for nothing of this page, while an enrollment's outcome says a vault
            // was made for a new name: the frame under the dock reads the new account's record as that guest.
            // ../enroll-note.ts `madeKept`. With the outcome gone it goes as any such session does.)
            if (!madeKept(window.localStorage)) clearGuestSession();
            session = undefined;
        }
    }
    const back = await returning;
    // AN ACCOUNT NAMED IN THE ADDRESS FOR GETTING IT BACK, OR FOR CHANGING ITS KEY TO THE PASSKEY (`intent=recover|
    // import&account=<name>`), only on this page's own word (switch-sent.ts `noteTakeover`), or where this tab is
    // back from the vault's page with what it asked for there. Written by anyone else the name is dropped, with
    // `convert`: the step asks for a name as it does of anyone, and no passkey is asked for on an address.
    {
        const intent = query.get("intent");
        const named = query.get("account");
        if (step === "account" && (intent === "recover" || intent === "import") && named !== null && !(takeTakeover(query.get("app") ?? "", intent, named) || !!back)) {
            for (const name of ["account", "convert"]) query.delete(name);
            window.history.replaceState(window.history.state, "", `${window.location.pathname}?${query}`);
        }
    }
    // THE NODE'S ADMIN PAGE SENT THE VISITOR HERE for this passkey's keys for an account (handover-request.ts). It
    // is taken only if the node says so, asked on the admin page's host of this network. Then it is the Recover step
    // for that account: reached with the passkey this browser has, or, where it has none, with one made now (as
    // "Recover it" does). The step offers the keys only for an account no key controls, and asks the node again.
    // Not taken: the first screen, and one line.
    if (handoverArrived) {
        const request = handoverArrived.request;
        handoverArrived = undefined;
        const taken = !!request && (await isPending(request, rootHost(), (url, init) => fetch(url, init)));
        // NOT TAKEN: the page goes on as its ordinary self, all of it (what a visitor came back from the vault's
        // page with, signing out, a person who is signed in sent on to their app), and says one line where it ends
        // on one of its own screens (`start`'s end).
        if (!taken) handoverRefused = true;
        // FOR AN ACCOUNT A KEY ALREADY CONTROLS nothing is offered and nothing is said, pending or not: the ordinary
        // page. The key record is read BEFORE anything is offered, signed in or not (`offersHandover`: a node that
        // lets no visitor read it is taken at its word that its admin page asked; the Recover step reads the record
        // again, with a session, before any key is shown: account.ts).
        const record: KeyRecord = !taken
            ? "none"
            : await fetchRecord(siblingOrigin("auth-sig"), request!.account, session?.token).then(
                  (found): KeyRecord => (found ? "keyed" : "none"),
                  (): KeyRecord => "unreadable",
              );
        if (offersHandover(taken, record)) {
            keepRequest(window.sessionStorage, request!, Date.now());
            if (session) {
                go("account", { intent: "recover", account: request!.account });
                return;
            }
            // (Not signed in here: the hand-over's own screen, and nothing asked of the device before a press.)
            offerHandover(request!.account);
            return;
        }
    }
    if (back?.resume.kind === "signup") {
        // The sign-up it was for is gone (its session ran out).
        back.unlocked?.wipe();
        window.sessionStorage.setItem(SAY_ONCE_KEY, "That sign-up took too long. Start again below.");
    }

    const forget = $("btn-forget");
    const signOut = async () => {
        working("Signing out");
        const unused = loadDevice().accounts.length === 0;
        const credentialId = window.localStorage.getItem(HAS_PASSKEY_KEY);
        const stayed = await signOutEverywhere();
        if (stayed) {
            // NOT SIGNED OUT YET (remove-here.ts): an account's key is still in this browser, or it is still signed in
            // to an app. The page is still signed in and SAYS WHO STAYED, IN PLACE, with the same press under it: no
            // load, since the commonest cause is a network that cannot be reached, and a load would then put the
            // browser's own error page where the sentence and the press are.
            const said = notSignedOutWords(stayed, (app) => `${app === destination.app ? servedAt : app}.${rootName}`);
            // (Who is in front may be one that went.)
            const device = loadDevice();
            const who = device.current ?? "No account yet";
            $("foot-id").textContent = device.displayName ? `${device.displayName} · ${who}` : who;
            // Above the accounts' list where that is this page's step (always so in the dock's frame): the accounts
            // that went leave it. A step that has not begun yet says it when it has.
            if (listAgain) return listAgain(said);
            if (step === "manage") listSays = said;
            if (inDock) return;
            // On any other step: the page's one-sentence screen (as `showNoKey`), "Try again" being this press.
            return showNotSignedOut(said, () => void signOut());
        }
        // (In the dock's frame: the dock's own page says what is so now. No sign-in is shown in a frame.)
        if (inDock) return leave(`${DOCK_ORIGIN}/`, true);
        forget.hidden = true;
        $("foot-id").textContent = "";
        $<HTMLInputElement>("start-name").value = "";
        verifiedHolder = {};
        wanted = undefined;
        chosenLabel = undefined;
        renderWelcome();
        // A passkey that never became an account is only clutter in the
        // password manager; offer to take it out.
        if (unused && credentialId && (await canDiscardPasskey())) {
            setBelow("Signed out. This passkey has no accounts.", {
                label: "Remove it from your password manager",
                run: async () => {
                    await discardPasskey(credentialId);
                    forgetPasskeyHint();
                    renderWelcome();
                    setBelow("Removed.");
                },
            });
        }
    };
    forget.addEventListener("click", () => void signOut());

    // A NEW ACCOUNT'S FIRST TRANSACTION (activate-round.ts): the dock sent the tab here to have it signed and sent for
    // a name whose vault was made in this browser, or the tab is back from the vault's page with that name's passkey.
    // The step is all that runs for such an address from here on. It ends with the person signed in as the new
    // account and on the way to the dock, or with the tab sent back to the dock, or on the one sentence that asks for
    // the passkey. Only in a tab of its own.
    // (HERE, and not beside the enrollment's round above: the step's entry is this page's log-in, which needs what the
    // page has settled by now, as the log-in after a return from the vault's page below does.)
    if (query.has("activate") && window.top === window) {
        return activateStep(activateNamed(query), back, {
            going: { app: destination.app, path: destination.path },
            note: () => takeActivationNote(window.localStorage, Date.now()),
            endQuiet: () => window.sessionStorage.removeItem(QUIET_KEY),
            held: async () => {
                const handle = lastHandle();
                return handle ? unlockedByHandle(handle) : undefined;
            },
            ask: ({ name, word }, digest) => readPasskey(undefined, { kind: "activate", name, word, digest }, false, name),
            working: (name) => working(...finishingWords(name)),
            needsPasskey: showPasskeyNeeded,
            // (The passkey's own session, kept as a sign-up's is: the record is read and the arguments are packed as that guest.)
            session: async (unlocked) => {
                const session = await guestLogin(unlocked);
                saveGuestSession(session);
                return network(session);
            },
            keys: (unlocked, name) => accountKeys(unlocked, name, 0n, 0n),
            record: (net, name) => fetchRecord(net.siblingOrigin("auth-sig"), name, net.token),
            send: pushActivation,
            // (`signIn`, as for a visitor back from the vault's page with the name's passkey; `first` says what differs.)
            enter: async (unlocked, name, madeHere) => {
                let entered = true;
                await signIn({ resume: { kind: "signin", name }, unlocked }, false, { notShown: () => void (entered = false), madeHere });
                return entered;
            },
            outcome: (word, name) => outcomeOf(window.localStorage, word, name),
            keep: (outcome) => keepOutcome(window.localStorage, outcome),
            keepWords: (word, name, words) => keepWords(window.localStorage, word, name, words),
            home: async () => window.location.replace(`${await resolveAppOrigin(destination.app)}${destination.path}`),
        });
    }

    // The visitor is back from the vault's page: what they started on this
    // page carries on with what the passkey unlocked there.
    if (back?.resume.kind === "signin") {
        renderWelcome();
        await signIn(back as Returned & { resume: { kind: "signin" } });
        return;
    }
    if (back?.resume.kind === "takeover") {
        renderWelcome();
        await takeOverWith(back.resume.name, back.resume.intent, back);
        return;
    }
    if (back?.resume.kind === "unlock") {
        // An owner action on a step of this page. The step is shown again
        // and, where it says what the passkey was for, carries that on
        // (manage.ts); otherwise the visitor chooses the action again. The
        // passkey is not asked for a second time.
        if (back.unlocked) {
            returnedForUnlock = back.unlocked;
            returnedAction = back.resume.action;
        }
    }

    // "intent=guest": an app's Log out. The account leaves this app, and
    // the visitor goes back to it. An app that serves visitors who are not
    // signed in (the network's front page) shows them its own page; any
    // other has the node send them here again, where they are asked which
    // account to use, as on a first visit.
    // ASKED, NEVER DONE ON THE ADDRESS ALONE (e4-not-logged-out-by-an-address): any page of any site can send a
    // visitor to this address, and what it names is theirs to write. An app's own "Log out" does not come this way:
    // its page asks the supervisor's frame under it, which knows which app's page asks (host/sign-out.ts; common-lib
    // `account.signOut()`). What arrives here is a link, a page that frame could not serve, or somebody else's
    // doing: the visitor is asked, and only their press on this page logs the app out. Telling the app's own
    // navigation by where it came from was tried (`sentByApp`, enter.ts) and broke every app's "Log out": the apps'
    // pages send no referrer.
    if (query.get("intent") === "guest") {
        const appOrigin = await resolveAppOrigin(destination.app);
        // THE DOCK'S OWN SIGN-OUT, WHERE THE VAULT DID NOT SAY IT FORGOT THE ACCOUNT'S KEY (gofractally/psibase#3400;
        // key-stands.ts). The dock's page sends the tab here where the frame under it answered that the sign-out was
        // not all done. The rest of it IS done by then (host/sign-out.ts), and this page asked the vault again as it
        // started (above). Where THE DOCK IS NOBODY'S BY THIS PAGE'S RECORD (`who`: that sign-out wrote it as left)
        // and somebody was named as the load began, the arrival WAITS for that answer, on the page's "working"
        // screen and no longer than the vault client's own bound. Nobody named any more: the sign-out is done now,
        // and the tab goes on to the dock's first page with no question. Somebody still named: one sentence says
        // whose key is still in this browser, with "Try again" (the vault asked once more, for those) and "Your
        // accounts". The question's "Stay signed in" has no place there: the account is signed out of the dock
        // already. THE DOCK STILL SOMEBODY'S (the tab is sent here also for a sign-out of which nothing was done, and
        // a name may stand from an earlier one: key-stands.ts `arrivalWaits`), NOBODY NAMED AS THE LOAD BEGAN, AND
        // EVERY OTHER APP: the question below.
        const dockArrival = destination.app === DOCK_APP;
        const who = accountFor(destination.app);
        if (arrivalWaits(dockArrival, who, keyStoodAtStart)) {
            const settle = (left: readonly string[]) => {
                if (arrivalShows(dockArrival, who, keyStoodAtStart, left) === "on") return window.location.replace(`${appOrigin}${destination.path}`);
                showNotSignedOut(keyStandsWords(left), () => {
                    working("Signing out");
                    void keyForgets.askAll(left).then(settle);
                });
            };
            working("Signing out");
            settle(await keyRetried);
            return;
        }
        // THE DOCK'S, OPEN AS AN ACCOUNT BY THIS PAGE'S RECORD, IS THE PERSON'S SIGN-OUT, and the question says so in
        // its own words; every other is an app's "Log out", in the words it had (leave-press.ts says what each does).
        const at: LeaveAt = { app: destination.app, origin: appOrigin, who };
        /** The account that signs out, where the press is the person's sign-out. */
        const leaves = isPersons(at) ? at.who : undefined;
        const go = $<HTMLButtonElement>("leave-go");
        if (leaves !== undefined) {
            const words = signOutWords(leaves, wayBackHere(leaves));
            $("leave-title").textContent = words.title;
            $("leave-detail").textContent = words.detail;
            go.textContent = words.go;
        } else {
            $("leave-title").textContent = `Log out of ${servedAt}.${rootName}?`;
            $("leave-detail").textContent = who
                ? `${servedAt}.${rootName} is open as ${who} in this browser. Logging out ends that; your account stays on this browser, and other apps are not affected.`
                : `Logging out ends what ${servedAt}.${rootName} holds of your account in this browser. Other apps are not affected.`;
        }
        const press = async (): Promise<void> => {
            go.disabled = true;
            working("Signing out", leaves === undefined ? `of ${servedAt}.${rootName}` : "");
            // (What the press does, and in which order, is leave-press.ts; these are the page's doors for it.)
            const ended = await leavePress(at, {
                logout: logoutFor,
                drop: dropHostSession,
                leave: (app) => rememberChoice(app, undefined),
                note: noteLeftByPress,
                warn: (e) => console.warn(e),
                entered: enteredAppAs,
                forget: keyForgets.forget,
            });
            // DONE, and always after an app's "Log out": back to the app. NOT ALL OF IT (the person's sign-out only):
            // this address again, where the page takes up what is noted as it starts, as it does where the dock's own
            // sign-out was not all done (above). NONE OF IT (the same only): the page says so, with the press again.
            if (ended === "done" || leaves === undefined) return window.location.replace(`${appOrigin}${destination.path}`);
            if (ended === "unfinished") return window.location.reload();
            showNotSignedOut(notDoneWords(leaves, `${servedAt}.${rootName}`), () => void press());
        };
        go.onclick = () => void press();
        $("leave-stay").onclick = () => window.location.replace(`${appOrigin}${destination.path}`);
        show("leave");
        return;
    }

    // NOBODY PRESSED FOR THIS ROUND, and this page holds no session of its own to go on with (quiet-entry.ts
    // `goesStraightBack`): the visitor is sent back to the page they opened, as every quiet round that would take a
    // question is. They are not left on the first screen, which they did not ask for. (The round is over: its note
    // for this tab goes, so that what next brings the visitor here is taken for what it is.)
    if (destination.explicit && goesStraightBack(isQuiet(), !!session)) {
        window.sessionStorage.removeItem(QUIET_KEY);
        window.location.replace(`${await resolveAppOrigin(destination.app)}${destination.path}`);
        return;
    }
    if (session) {
        const device = loadDevice();
        const who = device.current ?? "No account yet";
        $("foot-id").textContent = device.displayName ? `${device.displayName} · ${who}` : who;
        forget.hidden = false;
        // "Log in to another account", from the accounts: the first
        // screen's form, for an account that exists (see `logInScreen`).
        if (logInScreen) {
            $<HTMLInputElement>("start-name").value = "";
            renderWelcome();
            return;
        }
        // THE PAGE DOES NOT ASK FOR THE PASSKEY BY ITSELF (the key round above: it asked for this key of the account
        // already, or the network could not say): it says so, with the one press, which asks.
        if (noKey) {
            const account = noKey;
            showNoKey(account, () => void toRelogin(account));
            return;
        }
// Sent from the account step: this account's key is not in the
        // vault, and logging in to it with its passkey puts it there.
        const relogin = query.get("relogin");
        // ONLY ON THIS PAGE'S OWN WORD (switch-sent.ts `reloginParams`), also where the app is entered as that
        // account already: an app's page could otherwise have its visitor told, in the network's voice, that their
        // keys were replaced on another device, and taken to their passkey. `relogin` in an address anybody wrote is
        // dropped, and the visit goes on as any other: nothing is said, nothing is chosen for the app, and no
        // passkey is asked for.
        // THE WORD IS THIS ARRIVAL'S, EXACTLY (gofractally/psibase#3359): the address carries the value this page
        // kept in its note when it sent itself here (`relogin_state`), and the note is taken out as it is read. No
        // clock decides it. The value goes from the address with the name.
        // (AND WHETHER A PERSON PRESSED FOR IT is the note's to say, never the address's: `reloginNote.pressed`.)
        const reloginNote = relogin && ANY_NAME_RULE.test(relogin) ? takeReloginNote(query.get("app") ?? "", relogin, query.get(RELOGIN_STATE)) : undefined;
        const reloginMeant = reloginNote !== undefined;
        if (relogin && reloginMeant && query.get("why") === "replaced") {
            // The account's keys on the chain are no longer the ones this
            // browser has (they were replaced on another device): said,
            // with the account's name filled in and its passkey offered.
            const kept = new URLSearchParams(window.location.search);
            kept.delete("relogin");
            kept.delete(RELOGIN_STATE);
            kept.delete("why");
            window.history.replaceState(null, "", `${window.location.pathname}?${kept}`);
            showReplaced(relogin);
            return;
        }
        if (relogin && !reloginMeant) {
            const kept = new URLSearchParams(window.location.search);
            kept.delete("relogin");
            kept.delete(RELOGIN_STATE);
            kept.delete("again");
            window.history.replaceState(null, "", `${window.location.pathname}?${kept}`);
        }
        if (relogin && reloginMeant) {
            const kept = new URLSearchParams(window.location.search);
            kept.delete("relogin");
            kept.delete(RELOGIN_STATE);
            window.history.replaceState(null, "", `${window.location.pathname}?${kept}`);
            // (The tab's mark for the account is not written here: it is written only where the page asks BY
            // ITSELF, and that is decided where the tab was sent from. key-again.ts.)
            // ("Continue as <name>" where the vault holds no key for it, and every other round that comes here for
            // one account: by the account's own way, its secret key where it signs in here with that. `askPasskey`.)
            // (PRESSED only where the note says a row's press sent the page here: account.ts `enter`. An arrival the
            // page sent itself to by itself, an address's `switch=` among them, is nobody's press.)
            await askPasskey(relogin, reloginNote.pressed);
            return;
        }
                if (step === "manage") {
            const { runManageStep } = await import("./manage");
            await runManageStep(pageContext(session));
            return;
        }
        if (step === "account") {
            const { runAccountStep } = await import("./account");
            await runAccountStep(pageContext(session));
            return;
        }
        // ONE RULE FOR A TAB THAT MAY HAVE BEEN SENT STRAIGHT BACK BY THE APP (arrival-does.ts `arrivalDoes`;
        // gofractally/psibase#2326, gofractally/psibase#3394). Its facts, as they are found here:
        //   - THE PERSON PRESSED "TRY AGAIN" on this page's screen for an app that sent them back (once-more.ts):
        //     this is the one load that follows the press. Their word, where an address is not: the app's session
        //     is ended and its login made anew, with the passkey where no key is kept.
        //   - THE TAB'S NOTES OF THE APP: the mark of a session this page posted into it, TAKEN as it is read, and
        //     what the page did by itself in the last half minute.
        //   - WHAT THE ARRIVAL SAYS OF ITSELF: a key round (above), a quiet round, or nothing.
        //   - WHAT THE VAULT'S FRAME KEEPS for the account: asked for a press and inside the eight seconds, and
        //     nowhere else.
        const sentFor = accountFor(destination.app) || undefined;
        const pressed = takeTryAgain(window.sessionStorage, TRY_AGAIN_KEY, Date.now()) && !!sentFor && window.location.protocol !== "http:" && (await sessionAccepted(session));
        const noted = takeNotes(window.sessionStorage, NOTES, Date.now());
        if (pressed || noted.inside) {
            // INSIDE THE EIGHT SECONDS, nobody having pressed: we sent them to the app and the tab is here again.
            // Whether this browser's own session is at fault is asked of the node, not assumed. While the node
            // honours it, a passkey would prove nothing new and is not asked for (gofractally/psibase#2326).
            if (!pressed && (window.location.protocol === "http:" || !(await sessionAccepted(session)))) {
                sessionEnded(
                    window.location.protocol === "http:"
                        ? "This browser did not keep the sign-in for this app. Safari only keeps it over a secure (https) connection; over http, use Chrome."
                        : SESSION_ENDED,
                );
                return;
            }
            const account = sentFor;
            if (!account) {
                await toAccountStep(session);
                return;
            }
            // WHETHER A KEY OF THE ACCOUNT IS KEPT where a new login would be
            // signed is asked BEFORE anything is ended (once-more.ts,
            // gofractally/psibase#3237): an address that brings the tab here
            // twice is not the person's word. AND WHETHER THAT KEY WAS
            // REPLACED SINCE (gofractally/psibase#3369): then it is no key
            // for this, and the page says what its accounts say of it,
            // whatever the windows say.
            const kept = await keptKey(account);
            const keyKept = keyKeptNow(kept.vault, kept.replaced);
            // (The arrival's own note is left with the answer: the let-through's, or the page's one try.)
            const does = settleArrival(window.sessionStorage, NOTES, Date.now(), { pressed, ...noted, cause: causeOf(keyRoundDid, isQuiet()), vault: kept.vault, replaced: kept.replaced });
            if (does === "pressed") {
                // (Not where the kept key was replaced: the session is not ended for a login the node must refuse,
                // and the screen says so.)
                if (kept.replaced) showReplaced(account);
                else await loginAnew(session, account, keyKept);
                return;
            }
            if (does === "replaced") {
                showReplaced(account);
                return;
            }
            if (does === "stops") {
                showRefused(account, keyKept);
                return;
            }
            if (does === "says") {
                // A KEY ROUND THAT IS NOT LET THROUGH: the page let one through under half a minute ago, and the tab
                // is here for a key again. It says so, with the one press, which asks. The press is the person's
                // word, as "Try again" is: the tab's notes of the app go with it.
                showNoKey(account, () => {
                    forgetNotes(window.sessionStorage, NOTES);
                    void toRelogin(account);
                });
                return;
            }
            if (does === "anew") {
                // Once more, with a login made now: the one kept for this
                // app may be one the node no longer takes.
                await loginAnew(session, account, keyKept);
                return;
            }
            // (A KEY ROUND OR A QUIET ROUND THAT IS LET THROUGH, AND THE PAGE'S ONE TRY WHERE NO KEY IS KEPT:
            // NOTHING IS ENDED. The visit goes on below, by the ordinary road, with the session the app has.)
        }
        // An app sent the visitor here because the supervisor inside it
        // had no session, although this page has one. Find out which side
        // is wrong before sending them back into the same failure.
        // (Not when the app's page sent the visitor with a request of the
        // vault's frame there: then a key is wanted under the app's pages,
        // the session is as it should be, and the visitor goes on, by the
        // vault's own page, as anyone who is signed in.)
        // THAT THE BROWSER KEEPS APPS FROM SEEING THE SIGN-IN IS SAID ONLY WHERE IT DOES (key-again.ts `refreshed`,
        // gofractally/psibase#3359): the vault's frame in this page is asked whether it sees the vault's own
        // storage. Where storage is shared, nothing is kept from the app and nothing is said: the visit goes on
        // below, by the ordinary road, which makes the app's login anew. (The vault is asked only where this
        // page's session is good.)
        if (query.has("refresh") && !fromEnteringPage()) {
            const accepted = await sessionAccepted(session);
            const what = refreshed(accepted, !accepted || (await vaultSharesStorage()));
            if (what === "first-screen") {
                clearGuestSession();
                forget.hidden = true;
                $("foot-id").textContent = "";
                renderWelcome();
                return;
            }
            if (what === "kept-apart") {
                renderWelcome();
                setNotice(
                    "You are signed in, but this browser keeps apps from seeing it (it isolates each site's storage). Chrome works; in Safari this happens on localhost addresses.",
                );
                return;
            }
        }
        // Already signed in on this browser: no prompt, straight back.
        try {
            // (Not "Welcome back" in the round that takes up an arrival of the account at the app, where nobody comes
            // back: quiet-entry.ts `passingWords`; gofractally/psibase#3413. Who the app is entered as is read as
            // `goToDestination` reads it; the taking up wrote it on this load.)
            const here = accountFor(destination.app);
            working(...passingWords(here !== undefined && arrivedAt(arrivedNow, destination.app, here), destination.explicit ? `${destination.app}.${rootName}` : undefined));
            await goToDestination(session, false);
            return;
        } catch (e) {
            renderWelcome();
            setNotice(describeFailure(e));
            return;
        }
    }

    await verifyRemembered();
    renderWelcome();
    // Sent back here by a step of this page, with something to say. Said
    // once; a reload does not repeat it.
    const said = window.sessionStorage.getItem(SAY_ONCE_KEY);
    window.sessionStorage.removeItem(SAY_ONCE_KEY);
    // (Else, where this load found another chain at this address than the one recorded, that: network-record.ts.)
    const notice = openingNotice(said, networkSwitch.changed);
    if (notice) setNotice(notice);
};

void start().then(() => {
    if (!handoverRefused) return;
    handoverRefused = false;
    // (On the first screen, the account step's, or the person's accounts: whichever is shown. A visit that left
    // for an app says nothing.)
    const shown = (view: string) => document.getElementById(view)?.hidden === false;
    const line = document.getElementById(shown("view-account") ? "acct-notice" : shown("view-manage") ? "mg-notice" : "notice");
    if (line) {
        line.textContent = NOT_FROM_ADMIN;
        line.hidden = false;
    }
});
