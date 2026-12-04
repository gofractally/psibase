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
import { type HandOver, keepForVaultReturn, leaveBy, submitting } from "./last-step";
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
import { clearHostState } from "../host/storage-keys";
import { enterParams, enteringAgain, fromEnteringPage, lastStep, vaultPageAddress } from "./enter";
import { dropHeld, heldHandle, holdRoot, takeHeldRoot } from "./held-root";
import { takeKeyMissing, takeVaultLocked } from "../vault-locked";
import {
    type GuestSigner,
    type SignupEnv,
    beginSignup,
    endSignUp,
    loadSignUp,
    runSignupStep,
} from "./signup";
import {
    NETWORK_KEY,
    type Network,
    accountFor,
    carryPasskey,
    choiceFor,
    claimByName,
    clearDevice,
    credentialFor,
    dropPendingName,
    dropFromDevice,
    fetchRecord,
    forgetAccount,
    heldAccounts,
    logoutFor,
    rememberChoice,
    setCurrent,
    loadDevice,
    loginFor,
    notePending,
} from "./device";
import {
    Cancelled,
    type Carried,
    type PasskeyLabel,
    type Resume,
    type Returned,
    Unsupported,
    type Unlocked,
    accountOfUserId,
    canDiscardPasskey,
    forgetVaultKey,
    lastHandle,
    vaultKeepsKey,
    vaultSharesStorage,
    canLookUpSilently,
    fetchChainId,
    discardPasskey,
    fromB64Url,
    type SealedGrant,
    makePasskey,
    takeReturn,
    warmForLogIn,
    warmSupervisor,
    readPasskey,
    tellVaultChosen,
    vaultEnterAs,
} from "./passkey";

// ---------------------------------------------------------------- helpers

const $ = <T extends HTMLElement>(id: string) =>
    document.getElementById(id) as T;

const root = rootHost();
const rootName = root.replace(/:\d+$/, "");
const siblingOrigin = (service: string) =>
    `${window.location.protocol}//${service}.${root}`;

// ------------------------------------------------------------ destination

// The app and path come from the URL, so they are checked here and nothing
// else is trusted: the app must be a plain service name on this network and
// the path must stay on that app.
const ACCOUNT_NAME = /^[a-z][a-z0-9-]{0,17}$/;

interface Destination {
    app: string;
    path: string;
    /** False when the visitor came straight to the front door. */
    explicit: boolean;
}

const query = new URLSearchParams(window.location.search);

const readDestination = (): Destination => {
    const app = query.get("app");
    const path = query.get("path") ?? "/";
    const pathOk =
        path.startsWith("/") && !path.startsWith("//") && !path.includes("\\");
    if (app && ACCOUNT_NAME.test(app) && app !== "supervisor") {
        return { app, path: pathOk ? path : "/", explicit: true };
    }
    return { app: "homepage", path: "/", explicit: false };
};

const destination = readDestination();

// The host the app's pages are at, which is the name the visitor sees. It
// differs from `destination.app` for the home page (see `start`).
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
    // In place of this page: the sign-in page's steps are one entry in the tab's history, which
    // the app takes the place of at the end. A step that added an entry stayed behind the app,
    // and Back from the app landed on it, in the middle of a round that was over.
    window.location.replace(`${window.location.pathname}?${params}`);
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
];

const show = (view: View) => {
    for (const v of views) $(`view-${v}`).hidden = v !== view;
};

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

const HAS_PASSKEY_KEY = "psibase.has-passkey.v1";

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

// The first screen logs in. A first account is signed up for with the
// provider buttons under it (signup.ts), so for a stranger the button only
// ever says "Log in". Someone who has an account on this browser can also
// name a further one here, which one of their accounts then creates: for
// them the button says what it will do with the name as typed, "Log in"
// for a name that is an account, "Sign up" for one that is free, and both
// while that is not known.
//
// "LOG IN TO ANOTHER ACCOUNT" (`step=account&intent=login`, from the
// accounts' own button): the same form and the same `signIn`, for an
// account that exists and that this browser does not list. Its name is
// typed and its passkey signs in. Nothing is created from that screen: a
// name that is not an account greys the button out and is said to be none,
// as for a stranger, and the ways to make an account are the accounts' two
// other buttons.
const logInScreen = step === "account" && query.get("intent") === "login" && !query.get("name");
const mayCreateAnother = () => !logInScreen && heldAccounts().length > 0;
const neutralButton = () => (mayCreateAnother() ? "Sign up or log in" : "Log in");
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
 * Logging in is for an account that exists: on a browser with no account
 * of its own the button is greyed out until the name typed is one, and a
 * name that is not is said to be none, with the way to make an account.
 * (If the network cannot be asked, the button is left usable.)
 *
 * On a browser that has an account, the same field also names a further
 * account to make, and the button says which of the two it will do.
 */
/** The name the button was last settled for (and in which mode). */
let labelled: string | undefined;
const labelButtonForName = async (delay = 0) => {
    const button = $<HTMLButtonElement>("btn-create");
    const name = cleanName($<HTMLInputElement>("start-name").value);
    const loginOnly = !mayCreateAnother();
    // Asked about this very name already, and nothing else since: the
    // button stays as it is. (Leaving the field to press the button says
    // "changed" once more; greying the button out for a moment then would
    // swallow the press.)
    if (labelled === `${loginOnly}:${name}`) return;
    labelled = undefined;
    const seq = ++labelSeq;
    window.clearTimeout(labelTimer);
    if (!ANY_NAME_RULE.test(name)) {
        setButton(neutralButton());
        button.disabled = loginOnly;
        return;
    }
    // Not known yet whether it is an account.
    button.disabled = loginOnly;
    if (loginOnly) setButton(neutralButton());
    await new Promise((r) => (labelTimer = window.setTimeout(r, delay)));
    if (seq !== labelSeq) return;
    let label = neutralButton();
    let usable = true;
    let missing = false;
    try {
        const found = await lookUpName(name);
        if (found.exists) label = "Log in";
        else if (loginOnly) {
            usable = false;
            missing = true;
        } else if (!found.problem && NAME_RULE.test(name) && !name.endsWith("-")) label = "Sign up";
    } catch {
        // Not known; the button stays neutral, and usable.
    }
    if (seq !== labelSeq || $("view-welcome").hidden) return;
    setButton(label);
    button.disabled = !usable;
    labelled = `${loginOnly}:${name}`;
    if (missing) {
        const said = await noSuchAccount(name);
        if (seq !== labelSeq || $("view-welcome").hidden) return;
        setNotice(said);
    } else if (loginOnly && /^There is no account called /.test($("notice").textContent ?? "")) {
        setNotice();
    }
};

// ------------------------------------------------- "New here?": signing up

interface SignupProvider {
    name: string;
    label: string;
}

let providersAsked: Promise<SignupProvider[]> | undefined;
/** The sign-in providers a first account can be made with; none if the network is not making accounts. */
const signupProviders = () =>
    (providersAsked ??= fetch(`${siblingOrigin("x-signup")}/status`)
        .then((res) => (res.ok ? res.json() : { open: false, providers: [] }))
        .then((status: { open?: boolean; providers?: SignupProvider[] }) =>
            status.open ? (status.providers ?? []) : [],
        )
        .catch(() => {
            providersAsked = undefined;
            return [];
        }));

// The development provider keeps its own label; it is no identity check.
const providerButtonLabel = (provider: SignupProvider) =>
    provider.name === "dev" ? provider.label : `Continue with ${provider.label}`;

const signupEnv = (): SignupEnv => ({
    $,
    show,
    working,
    app: () => destination.app,
    path: destination.path,
    rootName,
    siblingOrigin,
    guestLogin: async (signer) => {
        const reply = await guestLoginWith(signer);
        return { token: reply.access_token, guest: reply.guest, exp: reply.exp };
    },
    passkeySession: async (unlocked) => {
        const session = await guestLogin(unlocked);
        saveGuestSession(session);
        warmSupervisor();
        await nameForPlugins(session);
        window.localStorage.setItem(HAS_PASSKEY_KEY, session.credentialId);
        return session;
    },
    rememberedPasskey: () => window.localStorage.getItem(HAS_PASSKEY_KEY) ?? undefined,
    forgetPasskey: forgetPasskeyHint,
    // The end of a sign-up: the visitor made this account, on their way to this app, just now.
    // The vault's own page takes that as their choice and does not ask again (`tellVaultChosen`).
    enterApp: async (session, name, grant) => {
        await tellVaultChosen(destination.app, name);
        await enterApp(session, name, true, grant);
    },
    firstScreen: (notice) => {
        if (notice) window.sessionStorage.setItem(SAY_ONCE_KEY, notice);
        window.location.replace(firstScreenUrl());
    },
    logIn: (name, notice) => {
        if (notice) window.sessionStorage.setItem(SAY_ONCE_KEY, notice);
        window.sessionStorage.setItem(LOG_IN_KEY, name);
        window.location.replace(firstScreenUrl());
    },
});

// An account this page has just found to be the visitor's own, made by a
// sign-up that did not get to its end: the first screen logs in to it
// without the name being typed again. Kept for the tab, not the address.
const LOG_IN_KEY = "psibase.sign-in.log-in.v1";

const firstScreenUrl = () =>
    `${window.location.pathname}?${new URLSearchParams(
        destination.explicit ? { app: destination.app, path: destination.path, ...enterParams() } : {},
    )}`;

/**
 * A sign-up through a provider, begun by the visitor's press on this page.
 *
 * THE REQUEST FIRST. In a browser that keeps the vault's storage apart under
 * each site, a new account's keys for the app's pages are made ready on the
 * vault's passkey page in the visit that makes the passkey (signup.ts,
 * `newAccountParams`), sealed to a request of the vault's frame in the app's
 * entering page. A page that was opened from that entering page has the
 * request (and so has one opened by a page that asked the frame itself, as
 * the home page does). One that was not (the app's own menu led here) has
 * none, and the sign-up then ended with the long way
 * round: to the entering page for a request, back here, to the vault's own
 * page, back here, and only then into the app. So the request is fetched
 * now, before the provider: the visitor goes by the app's entering page,
 * which sends them back here with it, and the sign-up goes on by itself
 * (`resumeSignupFirst`): two loads now for four later.
 *
 * What is kept meanwhile says only which provider's button was pressed, for
 * which app and path, in this tab, for a minute.
 */
const REQUEST_FIRST_KEY = "psibase.sign-in.request-first.v1";
interface RequestFirst {
    app: string;
    path: string;
    provider: string;
    beside: boolean;
    at: number;
}
const startSignup = async (provider: SignupProvider, beside: boolean) => {
    // (`beside` only: somebody has an account on this browser, so the vault's own page has been
    // open in it, and its frame here knows whether it sees that page's storage. On a browser
    // nobody has signed in on the frame cannot tell yet, and says "apart" in every browser:
    // going round for a request there would cost most browsers two loads for nothing. A first
    // sign-up has its request from the page that sent the visitor here.)
    if (beside && destination.explicit && !fromEnteringPage() && window.top === window && !(await vaultSharesStorage())) {
        working("One moment");
        window.sessionStorage.setItem(
            REQUEST_FIRST_KEY,
            JSON.stringify({ app: servedAt, path: destination.path, provider: provider.name, beside, at: Date.now() } satisfies RequestFirst),
        );
        // (In place of this page, as every hop of the round.)
        window.location.replace(`${await resolveAppOrigin(destination.app)}/common/enter?${new URLSearchParams({ path: destination.path })}`);
        return new Promise<void>(() => undefined);
    }
    if (beside) window.sessionStorage.setItem(SIGNUP_BESIDE_KEY, "1");
    await beginSignup(signupEnv(), provider);
};

/**
 * At page load: back from the app's entering page, where `startSignup` sent
 * the visitor for a request. The sign-up they pressed for goes on to the
 * provider. True if it did. (With or without a request: an entering page
 * whose frame could make none sends the visitor back all the same, and the
 * sign-up then ends as it did before.) Once: the note is taken first.
 */
const resumeSignupFirst = async (): Promise<boolean> => {
    let kept: RequestFirst | undefined;
    try {
        kept = JSON.parse(window.sessionStorage.getItem(REQUEST_FIRST_KEY) ?? "null") as RequestFirst;
    } catch {
        kept = undefined;
    }
    window.sessionStorage.removeItem(REQUEST_FIRST_KEY);
    if (!kept || kept.app !== servedAt || kept.path !== destination.path || !(Date.now() - kept.at < 60_000)) return false;
    // (Only a plain return from the entering page: an address that asks for a step of its own is not one.)
    if (step || query.has("signup")) return false;
    const provider = (await signupProviders()).find((p) => p.name === kept.provider);
    if (!provider) return false;
    working("One moment");
    if (kept.beside) window.sessionStorage.setItem(SIGNUP_BESIDE_KEY, "1");
    try {
        await beginSignup(signupEnv(), provider);
    } catch (e) {
        window.sessionStorage.removeItem(SIGNUP_BESIDE_KEY);
        window.sessionStorage.setItem(SAY_ONCE_KEY, describeFailure(e) ?? "");
        // Somebody signed in pressed it beside their accounts: back to those, not on into the app by itself.
        if (kept.beside) {
            go("account");
            return true;
        }
        return false;
    }
    return true;
};

/** The buttons under "New here?": one per provider. None for someone who has an account here. */
const renderProviders = async () => {
    const section = $("start-new");
    const list = $("start-providers");
    // (Nor on "Log in to another account": that screen makes no account.)
    const providers = logInScreen || mayCreateAnother() ? [] : await signupProviders();
    list.textContent = "";
    for (const provider of providers) {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "si-btn si-provider";
        button.dataset.provider = provider.name;
        button.textContent = providerButtonLabel(provider);
        button.addEventListener("click", () => {
            setNotice();
            void startSignup(provider, false).catch((e) => {
                renderWelcome();
                setNotice(describeFailure(e));
            });
        });
        list.append(button);
    }
    section.hidden = providers.length === 0;
};

const renderWelcome = () => {
    $("network").textContent = rootName;
    document.title = `Welcome · ${rootName}`;

    const knownPasskey = !!window.localStorage.getItem(HAS_PASSKEY_KEY);
    const holder = knownPasskey ? verifiedHolder : {};
    const greeting = holder.displayName ?? holder.name;
    $("headline").textContent = greeting ? `Welcome back, ${greeting}` : "Log in";
    $("lede").textContent = mayCreateAnother()
        ? "Enter your username. For another account, pick a new name: it gets a passkey of its own."
        : "Enter your username, and your passkey signs you in.";
    void renderProviders();
    const name = $<HTMLInputElement>("start-name");
    if (!logInScreen && !name.value && holder.name) name.value = holder.name;
    setButton(neutralButton());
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
        $("headline").textContent = "Log in to another account";
        $("lede").textContent = "Enter its username. Its passkey signs you in.";
        // (To the accounts: the step before this one is not an entry of its own to go back to.)
        setBelow("", { label: "Back", run: () => go("account") });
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

/** Ends the session everywhere this browser holds it, and drops its keys. */
const signOutEverywhere = async () => {
    const apps: string[] = JSON.parse(
        window.localStorage.getItem(APPS_KEY) ?? "[]",
    );
    // Each app drops its own session, and with it the network-wide
    // identity that usage is counted under. The destination is included so
    // that identity goes even if no app was entered from this page.
    const hosts = new Set([...apps.filter((app) => ACCOUNT_NAME.test(app)), destination.app]);
    await Promise.allSettled(
        [...hosts].map(async (app) =>
            fetch(`${await resolveAppOrigin(app)}/common/end-session`, {
                method: "POST",
                credentials: "include",
            }),
        ),
    );
    // The active keys leave the supervisor's key store too; the passkey
    // brings them back at the next sign-in.
    for (const account of loadDevice().accounts) {
        await forgetAccount(account.name).catch((e) => console.warn(e));
        // And whatever key the vault kept for it: the plugins forget the
        // key the chain has now, and the vault's may be an older one.
        await forgetVaultKey(account.name);
    }
    window.localStorage.removeItem(APPS_KEY);
    // Nothing is kept that says who was here: not the name, and not which
    // passkey they used. The next visitor is a stranger, and a new name
    // typed here gets a passkey of its own.
    forgetPasskeyHint();
    clearDevice();
    clearGuestSession();
    await dropHeld();
    // And a sign-up that was under way, with the session it made for itself.
    await endSignUp();
    // Nor what the host of client plugins kept on this device: its rows
    // are filed under the account's name (host/storage-keys.ts).
    await clearHostState();
};

// The origin that actually serves an app. Some names are aliases that the
// node redirects (the home page is one), and a browser strips the origin
// from a form post that gets redirected to another host, which the app
// would then refuse. So the redirect is followed here first.
const resolveAppOrigin = async (app: string): Promise<string> => {
    const direct = siblingOrigin(app);
    try {
        const res = await fetch(`${direct}/common/rootdomain`, {
            redirect: "follow",
            // Nothing here is the visitor's; and a redirected reply that
            // allows any origin cannot be read with credentials.
            credentials: "omit",
        });
        const landed = new URL(res.url);
        const parent = (host: string) => host.split(".").slice(1).join(".");
        if (parent(landed.host) === parent(new URL(direct).host)) {
            return landed.origin;
        }
    } catch {
        // Fall through to the name as given.
    }
    return direct;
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
 */
const submitSession = async (session: GuestSession, visitorOnly = false, account?: string, grant?: SealedGrant) => {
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
        // A NEW ACCOUNT, whose passkey was made on the way here from this
        // app's entering page: the vault's passkey page made the app's pages
        // their keys in that visit (signup.ts, passkey.ts `makePasskey`),
        // sealed to the request this page was opened with. The vault's own
        // page has nothing left to do, and the last step is made now. Only
        // for the account and the app the grant was asked for: anything
        // else, and the visitor goes by the vault's page as ever, where the
        // grant is made anew. (If the sealed one-time key is no longer with
        // the node when the frame asks, the entering page sends the visitor
        // round once more, and that round goes by the vault's page too.)
        if (grant && grant.account === account && grant.app === destination.app && fromEnteringPage()) {
            await postSession(session, visitorOnly, grant.sealed);
            return;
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
        const request = query.get("enter");
        if (request && fromEnteringPage() && !enteringAgain()) {
            const statement = await vaultEnterAs(destination.app, account, request);
            if (statement) {
                await postSession(session, visitorOnly, statement);
                return;
            }
        }
        const record = await fetchRecord(siblingOrigin("auth-sig"), account, session.token).catch(() => undefined);
        const back = new URL(window.location.href);
        for (const name of ["vg", "vg_error"]) back.searchParams.delete(name);
        back.hash = "";
        // (With where the last step goes: the return from the vault's page makes it at once, last-step.ts.)
        const last = lastStep(await resolveAppOrigin(destination.app), query);
        rememberApp(destination.app);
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
        });
        const handle = heldHandle() ?? lastHandle();
        // (In place of this page: Back from the app is not to land in the middle of the round.)
        window.location.replace(
            vaultPageAddress(siblingOrigin("vault"), query, {
                account,
                app: destination.app,
                back: back.href,
                handle,
                owner: record ? String(record.owner.seq) : undefined,
                active: record ? String(record.active.seq) : undefined,
                keyFile: loadDevice().accounts.find((a) => a.name === account)?.source === "imported",
                quiet: isQuiet(),
            }),
        );
        return new Promise<void>(() => undefined);
    }
    await postSession(session, visitorOnly);
};

/**
 * "quiet": an app that serves visitors sent a signed-in browser here by itself (`quiet=1`), to be
 * entered with no question. The round goes by the app's entering page, which does not carry the
 * word, so it is noted for this tab and this app for a minute.
 */
const QUIET_KEY = "psibase.sign-in.quiet.v1";
const isQuiet = (): boolean => {
    try {
        if (query.get("quiet") === "1") {
            window.sessionStorage.setItem(QUIET_KEY, JSON.stringify({ app: destination.app, at: Date.now() }));
            return true;
        }
        const kept = JSON.parse(window.sessionStorage.getItem(QUIET_KEY) ?? "null") as { app?: string; at?: number } | null;
        return !!kept && kept.app === destination.app && Date.now() - (kept.at ?? 0) < 60_000;
    } catch {
        return query.get("quiet") === "1";
    }
};

/** Set while a sign-up through the provider is under way that someone signed in began from the chooser (account.ts). */
const SIGNUP_BESIDE_KEY = "psibase.sign-up.beside.v1";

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

/**
 * At page load: back from the vault's own page (`vg=1`). The marks and the
 * fragment are taken out of the address; if this tab was on its way into
 * this app a moment ago, the session is handed over now, with the sealed
 * grant the vault returned, if it returned one. True if that was done.
 */
const resumeHandOver = async (): Promise<boolean> => {
    if (query.get("vg") !== "1") return false;
    const here = new URL(window.location.href);
    const sealed = new URLSearchParams(here.hash.slice(1)).get("vg");
    const error = here.searchParams.get("vg_error");
    for (const name of ["vg", "vg_error"]) here.searchParams.delete(name);
    here.hash = "";
    window.history.replaceState(window.history.state, "", here.href);
    let kept: HandOver | undefined;
    try {
        kept = JSON.parse(window.sessionStorage.getItem(HAND_OVER_KEY) ?? "null") as HandOver;
    } catch {
        kept = undefined;
    }
    window.sessionStorage.removeItem(HAND_OVER_KEY);
    if (error === "quiet") {
        // The app sent the visitor here by itself and the vault's page would have had to ask:
        // nothing was asked or given, and the visitor goes back to the page they opened.
        window.sessionStorage.removeItem(BOUNCE_KEY);
        window.sessionStorage.removeItem(QUIET_KEY);
        await undoLogin();
        window.location.replace(`${await resolveAppOrigin(destination.app)}${destination.path}`);
        return true;
    }
    if (error) {
        // The visitor did not let the app use the account (or the vault's
        // page could not): nobody is signed in to the app. The accounts are
        // shown, to choose again or not.
        window.sessionStorage.removeItem(BOUNCE_KEY);
        await undoLogin();
        go("account");
        return true;
    }
    if (!kept || kept.app !== destination.app || kept.path !== destination.path || !(Date.now() - kept.at < 10 * 60 * 1000)) return false;
    await postSession({ token: kept.token, exp: kept.exp }, kept.visitorOnly, sealed ?? undefined);
    return true;
};

/**
 * The last step. Opened from an app's entering page (`enter`), the session
 * goes back THERE: a top-level form post to `<app>/common/enter`, the same
 * fields as ever in its body (and `again=1` on the second round), and the
 * sealed grant, when the vault returned one, in the address's FRAGMENT,
 * which no server is sent. The entering page gives the token to the node
 * only after the vault's frame there has the key, or says none was needed.
 * Not opened that way: `/common/accept-session`, as before.
 */
const postSession = async (session: Pick<GuestSession, "token" | "exp">, visitorOnly = false, sealedGrant?: string) => {
    rememberApp(destination.app);
    const appOrigin = await resolveAppOrigin(destination.app);
    const maxAge = Math.max(0, session.exp - Math.floor(Date.now() / 1000));
    const last = lastStep(appOrigin, query, sealedGrant);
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

/** Whether the node still honours this session. */
const sessionAccepted = async (session: GuestSession): Promise<boolean> => {
    try {
        const res = await fetch(`${siblingOrigin("branding")}/graphql`, {
            method: "POST",
            headers: {
                "Content-Type": "application/graphql",
                Authorization: `Bearer ${session.token}`,
            },
            body: "{ __typename }",
        });
        return res.status !== 401;
    } catch {
        return true;
    }
};

/**
 * The name the supervisor's plugins know the destination by. For them the
 * app served at the host named after the network is `homepage` (supervisor.ts
 * setParentOrigination), so an account is signed in to it under that name.
 * The network's name is asked of the node, as the supervisor asks it, which
 * needs a session; where the bare name redirects says nothing about it (the
 * front page may be another app, such as `www`). Until it is known the
 * destination stands as the host that serves it.
 */
const nameForPlugins = async (session: GuestSession) => {
    if (!destination.explicit) return;
    try {
        const res = await fetch(`${siblingOrigin("branding")}/graphql`, {
            method: "POST",
            headers: {
                "Content-Type": "application/graphql",
                Authorization: `Bearer ${session.token}`,
            },
            body: "{ networkName }",
        });
        if (!res.ok) return;
        const network = ((await res.json()) as { data?: { networkName?: string } }).data
            ?.networkName;
        if (network) destination.app = servedAt === network ? "homepage" : servedAt;
    } catch {
        // Not known; the destination stays as it is.
    }
};

// ------------------------------------------------------------ return leg

// If an app sends the visitor straight back here after we returned them, the
// session is not being accepted. Stop instead of bouncing forever.
const BOUNCE_KEY = `psibase.sign-in.returned.${destination.app}`;
const BOUNCE_WINDOW_MS = 8000;

const returnedRecently = (): boolean => {
    const at = Number(window.sessionStorage.getItem(BOUNCE_KEY) ?? 0);
    return Date.now() - at < BOUNCE_WINDOW_MS;
};

// The one further attempt made when an app sends the visitor back although
// the node honours this browser's session.
const RETRY_KEY = `psibase.sign-in.retried.${destination.app}`;

const retriedRecently = (): boolean => {
    const at = Number(window.sessionStorage.getItem(RETRY_KEY) ?? 0);
    return Date.now() - at < 4 * BOUNCE_WINDOW_MS;
};

/**
 * The visitor is signed in and the app still sent them back. Nothing they
 * can do with a passkey changes that, so none is asked for: the page says
 * what happened and offers to try again or to go to their accounts.
 */
const showRefused = (account: string) => {
    document.title = `Signed in · ${rootName}`;
    $("refused-title").textContent = `You are signed in as ${account}`;
    $("refused-detail").textContent =
        `${servedAt}.${rootName} did not accept the sign-in and sent you back here. ` +
        "Your passkey is not needed again.";
    $("btn-refused-retry").onclick = () => {
        window.sessionStorage.removeItem(BOUNCE_KEY);
        window.sessionStorage.removeItem(RETRY_KEY);
        window.location.reload();
    };
    $("btn-refused-accounts").onclick = () => go("manage");
    show("refused");
};

/**
 * Leaves for the destination as `account`. Nobody enters an app without an
 * account: a visitor who has only a passkey stays on this page until they
 * have one.
 */
const enterApp = async (
    session: GuestSession,
    account: string | undefined,
    signedIn = false,
    /** A new account's keys for the app's pages, made ready by the vault with its passkey (signup.ts). */
    grant?: SealedGrant,
) => {
    if (!account) {
        go("account");
        return;
    }
    window.sessionStorage.setItem(BOUNCE_KEY, String(Date.now()));
    if (!signedIn) await loginFor(destination.app, account);
    // This app, and no other: different apps may be different accounts,
    // and each keeps its own until it is switched there
    // (gofractally/psibase#2328).
    rememberChoice(destination.app, account);
    await submitSession(session, true, account, grant);
};

/**
 * An account could not be signed in to an app because the vault holds no
 * key for it in this browser. (A locked vault has a way of its own: the
 * vault's unlock page, see vault-locked.ts.) The account's
 * passkey puts that right (the vault derives the key again and keeps it),
 * so it is asked for, as when the name is typed on the first screen. Once:
 * true if that was done; if it did not help the last time, the failure is
 * the caller's to say.
 */
const keyAgain = async (e: unknown, account: string): Promise<boolean> => {
    const message = e instanceof Error ? e.message : String(e);
    const mark = `psibase.sign-in.key-again.${account}`;
    if (!/No key for this account/.test(message) || window.sessionStorage.getItem(mark)) {
        window.sessionStorage.removeItem(mark);
        return false;
    }
    window.sessionStorage.setItem(mark, String(Date.now()));
    renderWelcome();
    $<HTMLInputElement>("start-name").value = account;
    await signIn();
    return true;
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

const goToDestination = async (session: GuestSession, celebrate: boolean) => {
    // An app is entered as the account chosen for it. A visitor who has not
    // chosen for this app is asked, so an app never learns of an account
    // the visitor uses elsewhere; one with no account yet goes on to make
    // one. The exception is the network's own wallet, which while it has
    // no account of its own is entered as whoever this browser is signed
    // in as (device.ts accountFor).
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
        $("done-detail").textContent = `Welcome back, ${account}`;
        show("done");
        await new Promise((r) => setTimeout(r, 900));
    }
    try {
        await enterApp(session, account);
        window.sessionStorage.removeItem(`psibase.sign-in.key-again.${account}`);
    } catch (e) {
        // The account could not be signed in (paused, frozen, its key was
        // replaced elsewhere, or the network refused). Say so and let the
        // visitor choose.
        console.warn(e);
        // The vault holds no key for the account in this browser, or its
        // vault is locked: the account's passkey puts that right, so it is
        // asked for, as when the name is typed on the first screen. Once:
        // if that did not help, the failure is said.
        // "quiet": an app that serves visitors (the network's front page)
        // sent a signed-in browser here by itself, to be entered with no
        // question. Nobody asked for anything, so nothing is asked: the
        // visitor goes back to the page they opened, as a visitor.
        if (isQuiet()) {
            window.location.replace(`${await resolveAppOrigin(destination.app)}${destination.path}`);
            return;
        }
        if (await keyAgain(e, account)) return;
        go("account", { failed: account });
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
        working("Checking your passkey", "Follow the prompt from your device.");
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
let wanted: { name: string; exists: boolean } | undefined;
/** Whether an account of this name exists, and if not whether it could be made. */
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
const readStart = async (): Promise<{ name: string; exists: boolean } | undefined> => {
    const input = $<HTMLInputElement>("start-name");
    const name = cleanName(input.value);
    input.value = name;
    if (!name) {
        setNotice("Enter a username.");
        input.focus();
        return undefined;
    }
    if (!ANY_NAME_RULE.test(name)) {
        setNotice("A username is lowercase letters, digits and hyphens, starting with a letter.");
        return undefined;
    }
    working("Checking that name");
    const found = await lookUpName(name);
    if (!found.exists && !mayCreateAnother()) {
        // Logging in is for an account that exists. A name that is not one
        // is never turned into a sign-up here: a first account starts with
        // the buttons under "New here?".
        renderWelcome();
        setNotice(await noSuchAccount(name));
        return undefined;
    }
    if (!found.exists && (found.problem || !NAME_RULE.test(name) || name.endsWith("-"))) {
        renderWelcome();
        setNotice(
            `There is no account called ${name}. ` +
                (found.problem ??
                    "A new name needs 8 to 10 lowercase letters, digits or hyphens, starting with a letter."),
        );
        return undefined;
    }
    return { name, exists: found.exists };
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
 */
const signIn = async (back?: Returned & { resume: { kind: "signin" } }) => {
    setNotice();
    let unlocked: Unlocked | undefined;
    try {
        const start = back ? { name: back.resume.name, exists: back.resume.exists } : await readStart();
        if (!start) return;
        if (back) $<HTMLInputElement>("start-name").value = start.name;
        wanted = start;
        const name = start.name;
        // A new passkey is made under the name, so the password manager
        // shows it under something its holder recognises.
        chosenLabel = { account: name, name, displayName: name };
        // Each account has a passkey of its own. An existing account is
        // signed in to with its passkey: the one this browser knows opened
        // it, or, on a browser that does not know, whichever the visitor
        // picks from those they have (it is checked against the chain
        // below). A passkey is never created for a name that is taken. A
        // free name (only someone with an account on this browser gets
        // this far with one) is a further account and gets a new passkey;
        // one of their accounts then creates it.
        const resume: Resume = { kind: "signin", name, exists: start.exists };
        if (back?.error) throw back.error;
        unlocked =
            back?.unlocked ??
            (start.exists
                ? await obtainPasskey("existing", resume, credentialFor(name) ?? madeFor(name))
                : await obtainPasskey("create", resume, undefined, true));
        working("Signing you in", "Checking your keys with the network.");
        // A sign-in that opens nothing leaves this browser as it was: with
        // the session it had, if it had one, and never with a session for
        // a passkey that proved nothing.
        const before = loadGuestSession();
        const putBack = () => (before ? saveGuestSession(before) : clearGuestSession());
        const session = await guestLogin(unlocked);
        saveGuestSession(session);
        await nameForPlugins(session);
        // Which passkey this browser last used is noted only once it has
        // opened an account or is about to make one: a passkey that turns
        // out not to be the account's leaves nothing behind.
        const rememberPasskey = () =>
            window.localStorage.setItem(HAS_PASSKEY_KEY, session.credentialId);
        // The name that was typed is checked directly: this passkey is the
        // account's if it derives the account's key on the chain now. That
        // is the only test; the name a passkey carries is a label.
        let unusable = false;
        let opened = false;
        if (start.exists) {
            try {
                const result = await claimByName(network(session), unlocked, name);
                unusable = result === "not-usable";
                opened = result === "held";
            } catch (e) {
                console.warn("Could not check the account against the chain", e);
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
        }
        // Which account the passkey says it is for, to name it if it was
        // the wrong one.
        const labelled = accountOfUserId(unlocked.userId, bytesHex(unlocked.chainId));

        if (start.exists) unlocked.wipe();

        if (opened || unusable || !start.exists) rememberPasskey();

        if (opened) {
            // Theirs: signed in, and this app is entered as it. They named
            // the account and proved it is theirs, so they are not then
            // asked which account to continue as. Only a visit that came
            // for something else (the manage step, or recovering or
            // importing an account) goes on to that. A visit that came to
            // create another account and named one that exists is simply
            // signed in to it.
            setCurrent(name);
            const intent = query.get("intent");
            if (step === "manage" || (accountStep && intent && intent !== "new" && intent !== "login")) {
                const kept = new URLSearchParams(window.location.search);
                kept.delete("failed");
                window.location.replace(`${window.location.pathname}?${kept}`);
                return;
            }
            rememberChoice(destination.app, name);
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
            // The visitor typed this name and pressed Log in on the way to this app: where the
            // app is entered as that account, the vault's own page is told it was their choice.
            if (accountFor(destination.app) === name) await tellVaultChosen(destination.app, name);
            await goToDestination(session, true);
            return;
        }
        if (start.exists && unusable) {
            // Theirs, but paused or frozen: the manage step says what can
            // be done.
            go("manage", { account: name });
            return;
        }
        if (start.exists) {
            // An account, but not one these keys open.
            putBack();
            renderWelcome();
            if (unlocked.passwordUsed) {
                // The password is half of the keys: a wrong one derives
                // keys that match nothing. It is asked for again, on the
                // vault's page, at the next try.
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
            if (labelled && labelled.here && labelled.own && labelled.account === name) {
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
            // can be picked.
            setNotice(
                labelled && labelled.here && labelled.account !== name
                    ? `That is the passkey for ${labelled.account}. Choose the one named ${name}.`
                    : `${name} is taken, and this passkey does not control it.`,
            );
            offerOwnAccount(name);
            return;
        }
        // A free name: the next step makes the account, which one of the
        // visitor's own accounts creates. Which passkey was made for it is
        // noted too.
        notePending(name, session.credentialId);
        // What the passkey unlocked is kept for that step (held-root.ts),
        // so the visitor is not asked for it again a page later.
        await holdRoot(unlocked);
        unlocked.wipe();
        // The name goes along, so the next step creates that account
        // instead of asking what to call it.
        go("account", { intent: "new", name });
    } catch (e) {
        unlocked?.wipe();
        if (e instanceof Unsupported) {
            $("unsupported-detail").textContent = e.message;
            show("unsupported");
            return;
        }
        renderWelcome();
        if (e instanceof NoPasskeyChosen) {
            // The browser found nothing to use, or the visitor closed its
            // dialog. The same button now creates a passkey.
            if (wanted?.exists) {
                setNotice(`No passkey was used. ${wanted.name} needs the passkey it was created with.`);
                offerOwnAccount(wanted.name);
                return;
            }
            ++labelSeq; // The label below stands until the name changes.
            setButton("Create a passkey");
            setBelow("No passkey was used. New here? Create one.", {
                label: "Look again",
                run: () => void signIn(),
            });
            return;
        }
        if (e instanceof Cancelled && wanted?.exists) {
            // No passkey was used for a name that is an account: say what
            // it needs, and how someone whose account it is can go on.
            setNotice(`No passkey was used. ${wanted.name} needs the passkey it was created with.`);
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

const takeOverWith = async (
    name: string,
    intent: "recover" | "import",
    back?: Returned,
) => {
    setNotice();
    let unlocked: Unlocked | undefined;
    try {
        const resume: Resume = { kind: "takeover", name, intent };
        if (back?.error) throw back.error;
        // Recovering an account is for someone whose passkey for it is
        // gone: a new passkey is made for the account, one that replaces
        // no other (`fresh`), and the recovery installs its keys. A key
        // file needs no passkey of the account's: the passkey this browser
        // last used gives the session, and one is made only if there is none.
        chosenLabel = { account: name, name, displayName: name, fresh: true };
        if (back?.unlocked) {
            unlocked = back.unlocked;
        } else if (intent === "recover") {
            unlocked = await newPasskey(resume, false);
        } else {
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
        await nameForPlugins(session);
        window.localStorage.setItem(HAS_PASSKEY_KEY, session.credentialId);
        unlocked.wipe();
        go("account", { intent, account: name });
    } catch (e) {
        unlocked?.wipe();
        if (e instanceof Unsupported) {
            $("unsupported-detail").textContent = e.message;
            show("unsupported");
            return;
        }
        renderWelcome();
        setNotice(describeFailure(e));
    }
};

// What a passkey unlocked on the vault's page, for an owner action on one
// of this page's steps (see `unlock` below).
let returnedForUnlock: Unlocked | undefined;
// And what it was for, where the step carries that on by itself.
let returnedAction: Carried | undefined;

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
    unlock: async (why, detail, account, creating, carry) => {
        if (creating) {
            // Creating the account the visitor just asked for: what their
            // passkey unlocked a page ago is still here (held-root.ts).
            const kept = await takeHeldRoot(session.credentialId);
            if (kept) {
                if (kept.guest.publicKey === session.publicKey) return kept;
                kept.wipe();
            }
        }
        // A new account's keys come from the passkey that was made for it.
        // If this browser no longer knows which that is, any passkey the
        // visitor picked would do, and the account would be some other
        // account's passkey's: it starts again instead.
        if (creating && !loadRememberedCredential()) {
            throw new Error(
                "This sign-up was interrupted. Start again from the first screen: pick the name, and its passkey is made there.",
            );
        }
        working(why, detail);
        // The account's own passkey where this browser knows it; otherwise
        // the one last signed in with, which is the new account's when one
        // is being created and the one an account is being moved to when it
        // is recovered or converted.
        const known = !creating && account ? credentialFor(account) : undefined;
        const wantedId = known ?? loadRememberedCredential();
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
        unlocked ??= await readPasskey(wantedId, { kind: "unlock", action: carry }, false, account);
        if (!known && unlocked.guest.publicKey !== session.publicKey) {
            unlocked.wipe();
            throw new Error(
                "That is a different passkey from the one you signed in with.",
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
    enterApp: async (account, signedIn) => {
        if (signedIn && account) await tellVaultChosen(destination.app, account);
        await enterApp(session, account, signedIn);
    },
    isCancelled: (e) => e instanceof Cancelled,
    go,
});

// Which network this browser's sign-in data belongs to. Accounts, the
// account chosen for each app and the session are facts about one chain. A
// node that is started again on a new chain keeps its address, so what this
// browser remembered would otherwise be offered for accounts that no longer
// exist.

let networkChanged = false;

const forgetOtherNetwork = async () => {
    let id: string;
    try {
        id = Array.from(await fetchChainId(), (b) => b.toString(16).padStart(2, "0")).join("");
    } catch {
        return; // The node is unreachable; nothing to compare.
    }
    const known = window.localStorage.getItem(NETWORK_KEY);
    // A browser that has data but no record of its network is one that
    // last signed in before this check existed; it starts clean too.
    networkChanged = known !== null && known !== id;
    if (known !== id) {
        // Everything this browser remembered about accounts is about
        // another chain and goes. The passkey is not about any chain: it
        // still works and derives new keys here. So when the chain was
        // started again, the passkey stays remembered and is used for the
        // next sign-up instead of a second one being made, and the name its
        // holder went by is kept as a suggestion (`verifyRemembered` offers
        // it only if it is free on this chain).
        const before = loadDevice();
        const went = before.current ?? before.pendingName;
        const carry = networkChanged && !!window.localStorage.getItem(HAS_PASSKEY_KEY);
        clearDevice();
        if (carry) carryPasskey(went && NAME_RULE.test(went) && !went.endsWith("-") ? went : undefined);
        clearGuestSession();
        window.localStorage.removeItem(WHO_KEY);
        window.localStorage.removeItem(APPS_KEY);
        // What client plugins kept on this device is about that chain too.
        await clearHostState();
        window.localStorage.setItem(NETWORK_KEY, id);
    }
};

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
    // This load is the round's last step and has already left for the app (last-step.ts).
    if (submitting) return;
    // (Noted now: the round may leave this page before anything asks. See `isQuiet`.)
    isQuiet();
    $("network").textContent = rootName;
    // The network's name is the way home from any step of this page.
    $<HTMLAnchorElement>("network").href = `${window.location.protocol}//${root}/`;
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
        const to = new URLSearchParams({ do: "vault" });
        for (const name of ["account", "return", "fresh"]) {
            const value = query.get(name);
            if (value) to.set(name, value);
        }
        window.location.replace(`${siblingOrigin("vault")}/passkey.html?${to}`);
        return;
    }
    // A transaction in an app found the account's vault locked, and the
    // app's page sent the visitor here (vault-locked.ts): they go on to the
    // vault's page, which unlocks it with the passkey, and from there back
    // to the page they were on.
    if (query.has("refresh")) {
        const locked = takeVaultLocked();
        if (locked && ACCOUNT_NAME.test(locked)) {
            const app = query.get("app") ?? "";
            const path = query.get("path") ?? "/";
            const safe = path.startsWith("/") && !path.startsWith("//") && !path.includes("\\");
            const origin = app === "supervisor" ? window.location.origin : ACCOUNT_NAME.test(app) ? siblingOrigin(app) : "";
            if (origin) {
                window.location.replace(
                    `${siblingOrigin("vault")}/passkey.html?${new URLSearchParams({
                        do: "vault",
                        account: locked,
                        // What they were doing was not sent, and the page
                        // they go back to starts afresh: the vault's page
                        // says so before it sends them back.
                        again: "1",
                        return: `${origin}${safe ? path : "/"}`,
                    })}`,
                );
                return;
            }
        }
    }
    // A transaction in an app found that the vault keeps no key for the
    // account (none, or the one from before its signing key was replaced
    // on another device), and the app's page sent the visitor here
    // (vault-locked.ts): the account is logged in to again with its
    // passkey, which makes the vault take its present key, and the visitor
    // is told that what they were doing was not sent. Once: if that was
    // tried a moment ago and did not help, the page says what it can below.
    if (query.has("refresh")) {
        const missing = takeKeyMissing();
        if (missing && ANY_NAME_RULE.test(missing)) {
            const mark = `psibase.sign-in.key-again.${missing}`;
            // IN A BROWSER THAT KEEPS THE VAULT'S STORAGE APART UNDER EACH
            // APP, "no key" under an app's pages first of all means that
            // those pages were not given the account's keys yet (or the
            // copy there was dropped). That takes no passkey: the visitor
            // goes to the app's entering page, which starts the way in
            // again with a request of the vault's frame there, and the
            // vault's own page places the keys. (If the key the vault has
            // is not the one the network takes, it is the vault's own page
            // that finds that out, from the chain, and asks for the passkey
            // there.)
            const app = query.get("app") ?? "";
            const path = query.get("path") ?? "/";
            const pathOk = path.startsWith("/") && !path.startsWith("//") && !path.includes("\\");
            // (With a request already in the address — the vault's frame
            // under the app's page made one and the page passed it on — the
            // entering page is not needed to get one: this page goes on as
            // for anyone who is signed in, and the request goes with the
            // visitor to the vault's own page.)
            let placing = false;
            if (ACCOUNT_NAME.test(app) && app !== "supervisor" && !(await vaultSharesStorage())) {
                if (!fromEnteringPage()) {
                    window.location.replace(`${siblingOrigin(app)}/common/enter?${new URLSearchParams({ path: pathOk ? path : "/" })}`);
                    return;
                }
                placing = true;
            }
            if (placing) {
                // Nothing to log in to again: the keys are placed on the way back in.
            } else if (window.sessionStorage.getItem(mark)) {
                window.sessionStorage.removeItem(mark);
            } else {
                // Why: if the vault keeps a key for the account and it is
                // not the one the network takes, the account's signing key
                // was changed on another device. That is said afterwards;
                // where the vault keeps none (or cannot be asked), the
                // wording stays neutral.
                const replaced = (await vaultKeepsKey(missing)) === true;
                window.location.replace(
                    `${window.location.pathname}?${new URLSearchParams({
                        app: query.get("app") ?? "",
                        path: query.get("path") ?? "/",
                        ...enterParams(),
                        relogin: missing,
                        again: replaced ? "replaced" : "1",
                    })}`,
                );
                return;
            }
        }
    }
    // Back from the vault's page, where a passkey was made or used: the
    // log-in goes on from here, and what it needs is started at once.
    if (query.has("pk_state") && query.has("pk")) warmForLogIn();
    // (What the passkey unlocked is asked of the vault's frame while the
    // rest of this page's start goes on; it is waited for where it is used.)
    const returning = takeReturn();
    await forgetOtherNetwork();
    // The manage step has more to show than a sign-in card holds.
    if (step === "manage") document.body.dataset.layout = "wide";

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

    $("start-form").addEventListener("submit", (e) => {
        e.preventDefault();
        void signIn();
    });

    // Find where the app is served today before doing anything for it. A
    // name can redirect: a renamed network or a moved app leaves its old
    // name redirecting to the new one, and the network's bare name is sent
    // on to its front page. Signing an account in to a name that only
    // redirects fails, because a browser does not follow a redirect on a
    // cross-origin preflight.
    if (destination.explicit) {
        const served = new URL(await resolveAppOrigin(destination.app)).host.split(".")[0];
        if (ACCOUNT_NAME.test(served)) {
            servedAt = served;
            destination.app = served;
        }
    }

    let session = loadGuestSession();
    if (session) await nameForPlugins(session);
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
            clearGuestSession();
            session = undefined;
        }
    }
    const back = await returning;
    // Back from the app's entering page with the request a sign-up was sent for: on to the provider.
    if (await resumeSignupFirst()) return;
    // A sign-up under way (signup.ts): back from the provider, choosing
    // the username, back from the vault's page with the passkey that was
    // made for it, or come back to after the page was left. It has a
    // session of its own, and there is none of a passkey's.
    if (loadSignUp()) {
        // (`beside`: begun from the chooser by someone signed in, for a further account through
        // the provider. The session that is here is then no sign that the sign-up was left.)
        const beside = window.sessionStorage.getItem(SIGNUP_BESIDE_KEY) === "1";
        if ((!session || beside) && (query.get("signup") === "1" || !step)) {
            await runSignupStep(signupEnv(), back?.resume.kind === "signup" ? back : undefined);
            return;
        }
        // Someone signed in here since, or came for something else.
        window.sessionStorage.removeItem(SIGNUP_BESIDE_KEY);
        if (session) await endSignUp();
    } else {
        window.sessionStorage.removeItem(SIGNUP_BESIDE_KEY);
    }
    if (back?.resume.kind === "signup") {
        // The sign-up it was for is gone (its session ran out).
        back.unlocked?.wipe();
        window.sessionStorage.setItem(SAY_ONCE_KEY, "That sign-up took too long. Start again below.");
    }

    const forget = $("btn-forget");
    forget.addEventListener("click", async () => {
        working("Signing out");
        const unused = loadDevice().accounts.length === 0;
        const credentialId = window.localStorage.getItem(HAS_PASSKEY_KEY);
        await signOutEverywhere();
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
    });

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
    if (query.get("intent") === "guest") {
        working("Signing out", `of ${servedAt}.${rootName}`);
        await logoutFor(destination.app).catch((e) => console.warn(e));
        rememberChoice(destination.app, undefined);
        window.location.replace(`${await resolveAppOrigin(destination.app)}${destination.path}`);
        return;
    }

    if (session) {
        const device = loadDevice();
        const who = device.current ?? "No account yet";
        $("foot-id").textContent = device.displayName ? `${device.displayName} · ${who}` : who;
        forget.hidden = false;
        // A new account always starts the same way, signed in or not: a
        // name on the first screen, then a passkey of its own. Asking for
        // "another account" without a name is asking for that screen.
        // "Log in to another account", from the accounts: the first
        // screen's form, for an account that exists (see `logInScreen`).
        if (logInScreen) {
            $<HTMLInputElement>("start-name").value = "";
            renderWelcome();
            return;
        }
        if (query.get("intent") === "new" && !query.get("name")) {
            renderWelcome();
            $<HTMLInputElement>("start-name").value = "";
            $("headline").textContent = "Another account";
            $("lede").textContent =
                "Pick a name for it. It gets a passkey of its own. Or enter the name of an account you already have, to sign in to it here.";
            setButton(neutralButton());
            // (To the accounts: the step before this one is not an entry of its own to go back to.)
            setBelow("", { label: "Back", run: () => go("account") });
            return;
        }
// Sent from the account step: this account's key is not in the
        // vault, and logging in to it with its passkey puts it there.
        const relogin = query.get("relogin");
        if (relogin && ANY_NAME_RULE.test(relogin) && query.get("why") === "replaced") {
            // The account's keys on the chain are no longer the ones this
            // browser has (they were replaced on another device): said,
            // with the account's name filled in and its passkey offered.
            const kept = new URLSearchParams(window.location.search);
            kept.delete("relogin");
            kept.delete("why");
            window.history.replaceState(null, "", `${window.location.pathname}?${kept}`);
            renderWelcome();
            startName.value = relogin;
            onNameChange();
            $("lede").textContent =
                `The keys of ${relogin} were replaced on another device, so this browser can no longer sign as ${relogin}. Log in with ${relogin}'s passkey to use it here again.`;
            return;
        }
        if (relogin && ANY_NAME_RULE.test(relogin)) {
            const kept = new URLSearchParams(window.location.search);
            kept.delete("relogin");
            window.history.replaceState(null, "", `${window.location.pathname}?${kept}`);
            window.sessionStorage.setItem(`psibase.sign-in.key-again.${relogin}`, String(Date.now()));
            renderWelcome();
            $<HTMLInputElement>("start-name").value = relogin;
            await signIn();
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
        if (returnedRecently()) {
            // We sent them to the app and it sent them straight back: the
            // app's host did not take the sign-in. Whether this browser's
            // own session is at fault is asked of the node, not assumed.
            // While the node honours it, a passkey would prove nothing new
            // and is not asked for (gofractally/psibase#2326).
            const account = accountFor(destination.app) || undefined;
            if (window.location.protocol !== "http:" && (await sessionAccepted(session))) {
                if (!account) {
                    await toAccountStep(session);
                    return;
                }
                if (!retriedRecently()) {
                    // Once more, with a login made now: the one kept for
                    // this app may be one the node no longer takes.
                    window.sessionStorage.setItem(RETRY_KEY, String(Date.now()));
                    working("Welcome back", `Opening ${destination.app}.${rootName}`);
                    await logoutFor(destination.app).catch((e) => console.warn(e));
                    try {
                        await enterApp(session, account);
                        return;
                    } catch (e) {
                        console.warn(e);
                        if (await keyAgain(e, account)) return;
                    }
                }
                showRefused(account);
                return;
            }
            clearGuestSession();
            renderWelcome();
            setNotice(
                window.location.protocol === "http:"
                    ? "This browser did not keep the sign-in for this app. Safari only keeps it over a secure (https) connection; over http, use Chrome."
                    : "Your earlier sign-in is no longer valid here. Use your passkey to continue.",
            );
            return;
        }
        // An app sent the visitor here because the supervisor inside it
        // had no session, although this page has one. Find out which side
        // is wrong before sending them back into the same failure.
        // (Not when the app's page sent the visitor with a request of the
        // vault's frame there: then a key is wanted under the app's pages,
        // the session is as it should be, and the visitor goes on, by the
        // vault's own page, as anyone who is signed in.)
        if (query.has("refresh") && !fromEnteringPage()) {
            const valid = await sessionAccepted(session);
            if (!valid) {
                clearGuestSession();
                forget.hidden = true;
                $("foot-id").textContent = "";
                renderWelcome();
                return;
            }
            renderWelcome();
            setNotice(
                "You are signed in, but this browser keeps apps from seeing it (it isolates each site's storage). Chrome works; in Safari this happens on localhost addresses.",
            );
            return;
        }
        // Already signed in on this browser: no prompt, straight back.
        try {
            working(
                "Welcome back",
                destination.explicit
                    ? `Opening ${destination.app}.${rootName}`
                    : "",
            );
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
    if (said) setNotice(said.slice(0, 600));
    // An account a sign-up made without getting to its end: its passkey
    // signs in to it, with nothing typed again.
    const logInAs = window.sessionStorage.getItem(LOG_IN_KEY);
    window.sessionStorage.removeItem(LOG_IN_KEY);
    if (logInAs && ANY_NAME_RULE.test(logInAs)) {
        $<HTMLInputElement>("start-name").value = logInAs;
        if (!said) void signIn();
        return;
    }
    if (said) return;
    if (networkChanged) {
        setNotice(
            "This network was started afresh since you were last here. Your passkey still works: sign up again below, and it is used for your account here.",
        );
    }
};

void start();
