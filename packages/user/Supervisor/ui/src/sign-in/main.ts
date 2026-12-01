// The network's front door. An app host sends a visitor here when the node
// does not know who they are; the visitor signs in with a passkey and is
// returned to the page they asked for as one of their accounts. Nobody
// goes on to an app without an account.
//
// This page runs on the supervisor origin, the only origin allowed to use the
// passkey. The passkey secret, the root derived from it and every owner key
// stay in this page for the length of one action: they are never stored,
// never posted, and never handed to an app (gofractally/psibase#2275).
import {
    type GuestSession,
    clearGuestSession,
    loadGuestSession,
    rootHost,
    saveGuestSession,
} from "../guest-session";
import { looksLikeWif, wifDecode } from "@psibase/common-lib";

import { signText } from "./account-keys";
import {
    ANY_NAME_RULE,
    NAME_RULE,
    type PageContext,
    STARTED_OVER_KEY,
    type StartedOver,
    type View,
} from "./context";
import { dropHeld, holdRoot, sweepHeld, takeHeldRoot } from "./held-root";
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
    enteredAsSomeoneElse,
    fetchRecord,
    forgetChoice,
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
    type PasskeyLabel,
    type PrfResult,
    Unsupported,
    type Unlocked,
    accountOfUserId,
    canDiscardPasskey,
    canLookUpSilently,
    createPasskey,
    fetchChainId,
    onPasskeyWithoutSecret,
    discardPasskey,
    fromB64Url,
    unlockWith,
    readPasskey,
    userIdFor,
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
const step = query.get("step");
const accountStep = step === "account" || step === "manage";

const go: PageContext["go"] = (next, extra = {}) => {
    const params = new URLSearchParams({
        step: next,
        ...(destination.explicit ? { app: destination.app, path: destination.path } : {}),
        ...extra,
    });
    window.location.assign(`${window.location.pathname}?${params}`);
};

// ------------------------------------------------------------------ views

const views: View[] = [
    "welcome",
    "fallback",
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
    const name =
        choiceFor(destination.app) ||
        (held.length === 1 ? held[0] : undefined) ||
        (held.length === 0 ? device.pendingName : undefined);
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

// The button says what it will do with the name as typed: "Log in" for a
// name that is an account, "Sign up" for one that is free, and both while
// that is not known.
const NEUTRAL_BUTTON = "Sign up or log in";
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

const labelButtonForName = async (delay = 0) => {
    const seq = ++labelSeq;
    window.clearTimeout(labelTimer);
    const name = cleanName($<HTMLInputElement>("start-name").value);
    if (!ANY_NAME_RULE.test(name)) {
        setButton(NEUTRAL_BUTTON);
        return;
    }
    await new Promise((r) => (labelTimer = window.setTimeout(r, delay)));
    if (seq !== labelSeq) return;
    let label = NEUTRAL_BUTTON;
    try {
        const found = await lookUpName(name);
        if (found.exists) label = "Log in";
        else if (!found.problem && NAME_RULE.test(name) && !name.endsWith("-")) label = "Sign up";
    } catch {
        // Not known; the button stays neutral.
    }
    if (seq === labelSeq && !$("view-welcome").hidden) setButton(label);
};

const renderWelcome = () => {
    $("network").textContent = rootName;
    document.title = `Welcome · ${rootName}`;

    const knownPasskey = !!window.localStorage.getItem(HAS_PASSKEY_KEY);
    const holder = knownPasskey ? verifiedHolder : {};
    const greeting = holder.displayName ?? holder.name;
    $("headline").textContent = greeting ? `Welcome back, ${greeting}` : "Welcome";
    $("lede").textContent =
        "Enter your username. New here? Pick one, and a passkey makes it yours.";
    const name = $<HTMLInputElement>("start-name");
    if (!name.value && holder.name) name.value = holder.name;
    showPasswordField(passkeyNeedsPassword());
    setButton(NEUTRAL_BUTTON);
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

const guestLogin = async (unlocked: Unlocked): Promise<GuestSession> => {
    const exp = Math.floor(Date.now() / 1000) + 60;
    const proof = signText(
        `psibase guest login\n${rootName}\n${exp}`,
        unlocked.guest.secret,
    );
    const res = await fetch(`${siblingOrigin("transact")}/guest-login`, {
        method: "POST",
        headers: {
            "Content-Type": "application/json",
            Accept: "application/json",
        },
        body: JSON.stringify({ key: unlocked.guest.publicKey, exp, sig: proof }),
    });
    if (!res.ok) {
        throw new Error("The network did not accept the sign-in. Try again.");
    }
    const reply = (await res.json()) as GuestLoginReply;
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
    }
    window.localStorage.removeItem(APPS_KEY);
    // Nothing is kept that says who was here: not the name, and not which
    // passkey they used. The next visitor is a stranger, and a new name
    // typed here gets a passkey of its own.
    forgetPasskeyHint();
    clearDevice();
    clearGuestSession();
    await dropHeld();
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
const submitSession = async (session: GuestSession, visitorOnly = false) => {
    rememberApp(destination.app);
    const appOrigin = await resolveAppOrigin(destination.app);
    const maxAge = Math.max(0, session.exp - Math.floor(Date.now() / 1000));
    const form = document.createElement("form");
    form.method = "POST";
    form.action = `${appOrigin}/common/accept-session`;
    form.hidden = true;
    const field = (name: string, value: string) => {
        const input = document.createElement("input");
        input.type = "hidden";
        input.name = name;
        input.value = value;
        form.append(input);
    };
    field("token", session.token);
    field("path", destination.path);
    field("maxAge", String(maxAge));
    if (visitorOnly) field("visitorOnly", "1");
    document.body.append(form);
    form.submit();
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
) => {
    if (!account) {
        go("account");
        return;
    }
    window.sessionStorage.setItem(BOUNCE_KEY, String(Date.now()));
    if (!signedIn) await loginFor(destination.app, account);
    rememberChoice(destination.app, account);
    // The wallet follows who is signed in: a session it holds for another
    // account ends here, and its next page load is entered as this one.
    for (const app of enteredAsSomeoneElse(account, destination.app)) {
        const ended = await fetch(`${await resolveAppOrigin(app)}/common/end-session`, {
            method: "POST",
            credentials: "include",
        }).catch(() => undefined);
        if (ended?.ok) forgetChoice(app);
    }
    await submitSession(session, true);
};

const goToDestination = async (session: GuestSession, celebrate: boolean) => {
    // An app is entered as the account chosen for it. A visitor who has not
    // chosen for this app is asked, so an app never learns of an account
    // the visitor uses elsewhere; one with no account yet goes on to make
    // one. The exception is the network's own wallet, which is entered as
    // whoever this browser is signed in as (device.ts accountFor).
    const account = accountFor(destination.app) || undefined;
    if (!account) {
        go("account");
        return;
    }
    if (celebrate) {
        $("done-detail").textContent = `Welcome back, ${account}`;
        show("done");
        await new Promise((r) => setTimeout(r, 900));
    }
    try {
        await enterApp(session, account);
    } catch (e) {
        // The account could not be signed in (paused, frozen, its key was
        // replaced elsewhere, or the network refused). Say so and let the
        // visitor choose.
        console.warn(e);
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

const newPasskey = async () => {
    if (!chosenLabel) throw new Error("Enter a username first.");
    working("Creating your passkey", "Follow the prompt from your device.");
    return createPasskey(
        rootName,
        chosenLabel,
        () => working("One more touch", "Confirm once more to finish setting up."),
        // The passkey says which account it is for. One made to take an
        // account over never replaces a passkey that may still open it.
        userIdFor(chosenLabel.account, bytesHex(await fetchChainId()), chosenLabel.fresh === true),
    );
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
 */
const obtainPasskey = async (mode: Mode, credential?: Uint8Array): Promise<PrfResult> => {
    if (mode === "create") return newPasskey();
    if (mode === "existing") {
        // `credential` is the account's passkey if it is known; without
        // it the device offers the passkeys it has for this site.
        working("Checking your passkey", "Follow the prompt from your device.");
        return readPasskey(credential);
    }
    const remembered = loadRememberedCredential();
    if (remembered) {
        working("Checking your passkey", "Follow the prompt from your device.");
        return readPasskey(remembered);
    }
    if (await canLookUpSilently()) {
        working("Looking for your passkey");
        try {
            return await readPasskey(undefined, true);
        } catch (e) {
            if (!(e instanceof Cancelled)) throw e;
        }
        return newPasskey();
    }
    working("Checking for a passkey", "Follow the prompt from your device.");
    try {
        return await readPasskey();
    } catch (e) {
        if (e instanceof Cancelled) throw new NoPasskeyChosen();
        throw e;
    }
};

// ------------------------------------------ passkeys that give no secret
//
// Some passkey providers sign but derive no secret (fallback.ts). The page
// then keeps a recovery key in the password manager and asks for it at each
// sign-in. These are the two screens for that.

const fallbackShow = (mode: "keep" | "ask") => {
    $("fb-keep").hidden = mode !== "keep";
    $("fb-ask").hidden = mode !== "ask";
    $("fb-title").textContent =
        mode === "keep"
            ? "Please confirm that your passkey's password is saved"
            : "Enter your passkey's password";
    $("fb-lede").textContent =
        mode === "keep"
            ? "Your passkey works together with this password: you need both to sign in. Make sure your password manager saves it."
            : `This passkey works together with a password that this site made when the passkey was created. Look in your password manager for the entry for ${window.location.hostname} under your name. It is 52 characters and starts with K or L.`;
    $("fb-lede").classList.remove("si-bad");
    show("fallback");
};

// Password managers decide a form was submitted successfully when, after its
// submit event, the page moves on (a navigation within the document) and the
// fields are gone from view. The page does move on, so it says so; the field
// keeps its value a little longer for managers that read it late.
const submittedToPasswordManager = (field: HTMLInputElement) => {
    window.history.replaceState(window.history.state, "", window.location.href);
    window.setTimeout(() => (field.value = ""), 5000);
};

onPasskeyWithoutSecret(async (evidence) => {
    const { secretWithoutPrf } = await import("./fallback");
    return secretWithoutPrf(evidence, {
        keep: ({ wif, account }) =>
            new Promise<void>((resolve) => {
                const form = $<HTMLFormElement>("fb-keep");
                const key = $<HTMLInputElement>("fb-key");
                const show = $<HTMLButtonElement>("fb-show");
                const copy = $<HTMLButtonElement>("fb-copy");
                $<HTMLInputElement>("fb-keep-name").value = account;
                key.type = "password";
                key.value = wif;
                // Not read-only (some password managers skip read-only
                // fields), but not editable either.
                key.oninput = () => (key.value = wif);
                show.textContent = "Show";
                show.onclick = () => {
                    const hidden = key.type === "password";
                    key.type = hidden ? "text" : "password";
                    show.textContent = hidden ? "Hide" : "Show";
                };
                copy.textContent = "Copy";
                copy.onclick = () =>
                    void navigator.clipboard.writeText(wif).then(
                        () => (copy.textContent = "Copied"),
                        () => (copy.textContent = "Could not copy"),
                    );
                form.onsubmit = (e) => {
                    e.preventDefault();
                    key.type = "password";
                    submittedToPasswordManager(key);
                    working("Signing you in", "Deriving your keys on this device.");
                    resolve();
                };
                fallbackShow("keep");
            }),
        ask: () =>
            new Promise<string>((resolve, reject) => {
                passwordWasUsed = true;
                // What the first screen's field held is a hint: used once,
                // and if it turns out wrong the visible field asks again.
                if (suppliedPassword) {
                    const hint = suppliedPassword;
                    suppliedPassword = undefined;
                    resolve(hint);
                    return;
                }
                const form = $<HTMLFormElement>("fb-form");
                const input = $<HTMLInputElement>("fb-input");
                const name = $<HTMLInputElement>("fb-name");
                const device = loadDevice();
                // Filled in when this device knows it, so a password manager
                // matches its entry and never saves one without a name.
                name.value =
                    wanted?.name ?? device.current ?? device.accounts[0]?.name ?? device.pendingName ?? "";
                input.value = "";
                form.onsubmit = (e) => {
                    e.preventDefault();
                    const text = input.value;
                    // The password is one this site made: 52 characters
                    // that check themselves. Anything else is a slip (a
                    // wrong entry filled in, a character lost in a copy),
                    // said here, where it can be put right.
                    let wellFormed = looksLikeWif(text.trim());
                    try {
                        if (wellFormed) wifDecode(text.trim());
                    } catch {
                        wellFormed = false;
                    }
                    if (!wellFormed) {
                        const lede = $("fb-lede");
                        lede.textContent = `That is not the password this site made for ${name.value || "this passkey"}. It is 52 characters and starts with K or L. Check the entry for ${name.value || window.location.hostname} in your password manager.`;
                        lede.classList.add("si-bad");
                        input.focus();
                        input.select();
                        return;
                    }
                    $("fb-lede").classList.remove("si-bad");
                    submittedToPasswordManager(input);
                    working("Signing you in", "Deriving your keys on this device.");
                    resolve(text);
                };
                $("fb-cancel").onclick = () => reject(new Cancelled());
                fallbackShow("ask");
                (name.value ? input : name).focus();
            }),
    });
});

// ------------------------------------------------------- the first screen

// The name typed on the first screen, and whether an account has it.
let wanted: { name: string; exists: boolean } | undefined;
// What the first screen's password field held, if it looked like a password
// of ours. A hint only: a manager may have filled another name's entry.
let suppliedPassword: string | undefined;
// Whether this sign-in needed the passkey's password (a passkey that gives
// no secret).
let passwordWasUsed = false;

// The first screen's password field belongs to passkeys that work with a
// password, and is in the page only when this browser knows its passkey is
// one. A password field anywhere in a form makes a password manager offer
// to fill it, so for everyone else it is taken out of the document: they
// are asked for a passkey and nothing more (gofractally/psibase#2316). A
// passkey that turns out to need its password asks for it on its own screen
// after the passkey prompt.
let passField:
    | { wrap: HTMLElement; input: HTMLInputElement; parent: HTMLElement; before: Element | null }
    | undefined;

const passwordField = () => {
    if (!passField) {
        const wrap = $("start-pass-wrap");
        passField = {
            wrap,
            input: $<HTMLInputElement>("start-pass"),
            parent: wrap.parentElement as HTMLElement,
            before: wrap.nextElementSibling,
        };
    }
    return passField;
};

const showPasswordField = (visible: boolean) => {
    const field = passwordField();
    if (visible) {
        if (!field.wrap.isConnected) field.parent.insertBefore(field.wrap, field.before);
    } else {
        field.input.value = "";
        field.wrap.remove();
    }
};

/** Whether this device has used a passkey here that works with a password. */
const passkeyNeedsPassword = (): boolean => {
    const id = loadRememberedCredential();
    if (!id) return false;
    try {
        const hints = JSON.parse(
            window.localStorage.getItem("psibase.passkey-fallback.v1") ?? "{}",
        ) as Record<string, unknown>;
        return Array.from(id, (b) => b.toString(16).padStart(2, "0")).join("") in hints;
    } catch {
        return false;
    }
};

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
    if (!found.exists && (found.problem || !NAME_RULE.test(name) || name.endsWith("-"))) {
        renderWelcome();
        setNotice(
            `There is no account called ${name}. ` +
                (found.problem ??
                    "A new name needs 8 to 10 lowercase letters, digits or hyphens, starting with a letter."),
        );
        return undefined;
    }
    const typed = passwordField().input.value.trim();
    suppliedPassword = looksLikeWif(typed) ? typed : undefined;
    passwordWasUsed = false;
    return { name, exists: found.exists };
};

const network = (session: GuestSession): Network => ({
    siblingOrigin,
    token: session.token,
});

const signIn = async () => {
    setNotice();
    let unlocked: Unlocked | undefined;
    try {
        const start = await readStart();
        if (!start) return;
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
        // free name is a new account and gets a new passkey; the one
        // exception is a name carried over from a chain that was started
        // again, whose passkey this browser still has and uses once more.
        const carried = loadDevice();
        const reuse = !start.exists && carried.carriedPasskey === true && carried.pendingName === name;
        const prf = start.exists
            ? await obtainPasskey("existing", credentialFor(name))
            : reuse
              ? await obtainPasskey("existing", loadRememberedCredential())
              : await obtainPasskey("create");
        working("Signing you in", "Deriving your keys on this device.");
        unlocked = await unlockWith(prf);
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
        const held = heldAccounts();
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
            if (step === "manage" || (accountStep && intent && intent !== "new")) {
                const kept = new URLSearchParams(window.location.search);
                kept.delete("failed");
                window.location.replace(`${window.location.pathname}?${kept}`);
                return;
            }
            rememberChoice(destination.app, name);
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
            if (passwordWasUsed) {
                // The password is half of the keys: a wrong one derives
                // keys that match nothing. Ask for it in plain sight.
                showPasswordField(true);
                passwordField().input.value = "";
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
                        canDiscardPasskey() &&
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
        // A free name: the next step makes the account. With none yet it is
        // the free account, verified with a provider; with one already, one
        // of their accounts creates it.
        // Which passkey was made for it is noted too: if the sign-up is
        // given up, or the name is taken meanwhile, that passkey and no
        // other is the one to throw away.
        notePending(name, reuse ? undefined : session.credentialId);
        // What the passkey unlocked is kept for that step (held-root.ts),
        // so the visitor is not asked for it again a page later.
        await holdRoot(unlocked);
        unlocked.wipe();
        // The name goes along, so the next step creates that account
        // instead of asking what to call it.
        go("account", held.length ? { intent: "new", name } : {});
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

const takeOverWith = async (name: string, intent: "recover" | "import") => {
    setNotice();
    let unlocked: Unlocked | undefined;
    try {
        // Recovering an account is for someone whose passkey for it is
        // gone: a new passkey is made for the account, one that replaces
        // no other (`fresh`), and the recovery installs its keys. A key
        // file needs no passkey of the account's: the passkey this browser
        // last used gives the session, and one is made only if there is none.
        chosenLabel = { account: name, name, displayName: name, fresh: true };
        let prf: PrfResult;
        if (intent === "recover") {
            prf = await newPasskey();
        } else {
            try {
                prf = await obtainPasskey("auto");
            } catch (e) {
                if (!(e instanceof NoPasskeyChosen)) throw e;
                prf = await newPasskey();
            }
        }
        working("Signing you in", "Deriving your keys on this device.");
        unlocked = await unlockWith(prf);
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

const pageContext = (session: GuestSession): PageContext => ({
    session,
    app: destination.app,
    path: destination.path,
    rootName,
    net: network(session),
    $,
    show,
    working,
    unlock: async (why, detail, account, creating) => {
        if (creating) {
            // Creating the account the visitor just asked for: what their
            // passkey unlocked a page ago is still here (held-root.ts).
            const kept = await takeHeldRoot(session.credentialId, await fetchChainId());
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
        const unlocked = await unlockWith(
            await readPasskey(known ?? loadRememberedCredential()),
        );
        if (!known && unlocked.guest.publicKey !== session.publicKey) {
            unlocked.wipe();
            throw new Error(
                "That is a different passkey from the one you signed in with.",
            );
        }
        return unlocked;
    },
    enterApp: (account, signedIn) => enterApp(session, account, signedIn),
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
    $("network").textContent = rootName;
    // The network's name is the way home from any step of this page.
    $<HTMLAnchorElement>("network").href = `${window.location.protocol}//${root}/`;
    await forgetOtherNetwork();
    await sweepHeld();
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
        const making = !!device.pendingName && !!loadRememberedCredential();
        const intent = query.get("intent");
        const takingOver = step === "account" && (intent === "recover" || intent === "import");
        if (!device.accounts.length && !making && !takingOver) {
            clearGuestSession();
            session = undefined;
        }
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
        passwordField().input.value = "";
        verifiedHolder = {};
        wanted = undefined;
        chosenLabel = undefined;
        renderWelcome();
        // A passkey that never became an account is only clutter in the
        // password manager; offer to take it out.
        if (unused && credentialId && canDiscardPasskey()) {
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
        if (query.get("intent") === "new" && !query.get("name")) {
            renderWelcome();
            $<HTMLInputElement>("start-name").value = "";
            $("headline").textContent = "Another account";
            $("lede").textContent =
                "Pick a name for it. It gets a passkey of its own. Or enter the name of an account you already have, to sign in to it here.";
            setButton(NEUTRAL_BUTTON);
            setBelow("", { label: "Back", run: () => window.history.back() });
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
                    go("account");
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
        if (query.has("refresh")) {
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
    // Sent back from the account step: the name picked here could not be
    // had after all (somebody took it while its owner was being verified).
    // Said once; a reload does not repeat it.
    const startedOver = window.sessionStorage.getItem(STARTED_OVER_KEY);
    if (startedOver) {
        window.sessionStorage.removeItem(STARTED_OVER_KEY);
        let said: StartedOver | undefined;
        try {
            said = JSON.parse(startedOver) as StartedOver;
        } catch {
            said = undefined;
        }
        if (said && typeof said.name === "string" && ANY_NAME_RULE.test(said.name)) {
            const { name, problem, passkey } = said;
            setNotice(
                `${name} can't be used any more${typeof problem === "string" && problem ? `: ${problem}` : "."} Each account has a passkey of its own, so choose another name and a passkey is made for it.` +
                    (passkey === "removed"
                        ? ` Your password manager was told to remove the passkey made for ${name}.`
                        : passkey === "left"
                          ? ` The passkey made for ${name} opens nothing; you can delete it from your password manager.`
                          : ""),
            );
            return;
        }
    }
    if (networkChanged) {
        setNotice(
            "This network was started afresh since you were last here. Your passkey still works; sign up again to create your account on it.",
        );
    }
};

void start();
