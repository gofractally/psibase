// Signing up: a first account (gofractally/psibase#2275, #2334).
//
//   provider  ->  username  ->  passkey  ->  account created, signed in
//
// 1. "Continue with <provider>" on the first screen. There is no passkey
//    yet, so the provider step runs under a session of this page's own: a
//    key made here and thrown away at once (throwaway below).
// 2. Back from the provider, one screen proposes the provider's handle as
//    the username; it can be changed, and is checked as it is typed.
// 3. "Create <name>" is the visitor's click for the passkey: they are sent
//    to the vault's page, where the passkey is made for that name (with
//    its password, for a passkey that gives no secret) and the account's
//    vault with it, and come back with a handle and the account's two
//    public keys.
// 4. The account is created with those keys, still under the throwaway
//    session. Then the passkey's own session takes its place, the active
//    key goes into the supervisor's key store, and the visitor enters the
//    app as the account.
//
// THE THROWAWAY SESSION. A secp256k1 key is made in this page and signs
// one guest login; the key is dropped as soon as the node has answered,
// and never stored. What is kept is the node's session token for it, in
// this tab's sessionStorage (KEY below) and nowhere else: not in the
// supervisor's guest session, which is a passkey's. It is not derived from
// any passkey and opens nothing but the sign-up service, which ties the
// provider sign-in to it. It ends (the token is forgotten) when the account
// is made, when the sign-up is left, when the visitor signs out, and with
// the tab.
import { enterParams, newAccountParams } from "./enter";
import { secp256k1 } from "@noble/curves/secp256k1";
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, concatBytes, utf8ToBytes } from "@noble/hashes/utils";

import type { GuestSession } from "../guest-session";
import { NAME_RULE, type View, pushPrepared, setLinks } from "./context";
import {
    adoptFromVault,
    dropPendingName,
    fetchRecord,
    loadDevice,
    noteCredential,
    notePending,
    rememberOnDevice,
    sameKey,
} from "./device";
import { sha256Hex } from "./key-format";
import {
    Cancelled,
    type Resume,
    type Returned,
    type SealedGrant,
    type Unlocked,
    accountKeys,
    canDiscardPasskey,
    discardPasskey,
    fromB64Url,
    makePasskey,
    openVault,
    readPasskey,
} from "./passkey";

// ------------------------------------------------------------- throwaway

const KEY = "psibase.sign-up.v1";

interface SignUp {
    /** The node's session token for the throwaway key. */
    token: string;
    exp: number;
    /** The one-time value that ties the provider's answer to this tab. */
    secret?: string;
    /** The label of the provider the visitor chose, for what is said. */
    provider?: string;
    /** The name the visitor asked for, once they have. */
    name?: string;
}

/** Whoever signs a guest login: a public key (hex DER) and its signature over a text. */
export interface GuestSigner {
    publicKey: string;
    sign(text: string): string | Promise<string>;
}

// DER SubjectPublicKeyInfo header for a compressed secp256k1 point.
const SPKI_K1_COMPRESSED = Uint8Array.from([
    0x30, 0x36, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02,
    0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x22, 0x00,
]);

/**
 * Runs `login` with a key made now, and wipes the key when it is done:
 * the key exists for one signature.
 */
const withThrowawayKey = async <T>(login: (signer: GuestSigner) => Promise<T>): Promise<T> => {
    const secret = secp256k1.utils.randomPrivateKey();
    try {
        return await login({
            publicKey: bytesToHex(concatBytes(SPKI_K1_COMPRESSED, secp256k1.getPublicKey(secret, true))),
            sign: (text) => secp256k1.sign(sha256(utf8ToBytes(text)), secret, { lowS: true }).toCompactHex(),
        });
    } finally {
        secret.fill(0);
    }
};

export const loadSignUp = (): SignUp | undefined => {
    try {
        const kept = JSON.parse(window.sessionStorage.getItem(KEY) ?? "null") as SignUp | null;
        return kept && typeof kept.token === "string" && kept.exp > Date.now() / 1000 + 30 ? kept : undefined;
    } catch {
        return undefined;
    }
};

const saveSignUp = (signUp: SignUp) => window.sessionStorage.setItem(KEY, JSON.stringify(signUp));

/**
 * Ends the throwaway session: its token is forgotten. (The node has no way
 * for a session without an account to give its token back: `/logout` is
 * answered for an account's session only. The token opens nothing but the
 * sign-up service, and runs out by itself.)
 */
export const endSignUp = async (): Promise<void> => {
    window.sessionStorage.removeItem(KEY);
    // (And the mark that it was begun beside somebody's accounts: it says nothing once the sign-up is over.)
    window.sessionStorage.removeItem(SIGNUP_BESIDE_KEY);
};

/** Set, for the tab, while a sign-up through the provider is under way that someone signed in began from the accounts (account.ts). */
export const SIGNUP_BESIDE_KEY = "psibase.sign-up.beside.v1";

// ------------------------------------------------------------ the pages

interface LinkInfo {
    provider: string;
    handle: string;
    account?: string | null;
    pending?: string | null;
}

interface Status {
    open: boolean;
    providers: { name: string; label: string }[];
    link?: LinkInfo | null;
}

/** What the sign-up needs of the page it is on (main.ts). */
export interface SignupEnv {
    $: <T extends HTMLElement>(id: string) => T;
    show: (view: View) => void;
    working: (title: string, detail?: string) => void;
    /** The app the visitor is on their way to, as the plugins know it, and the page in it. */
    app: () => string;
    /** The first label of the app's host (what the app is to everything but the plugins). */
    appHost: () => string;
    path: string;
    rootName: string;
    siblingOrigin: (service: string) => string;
    /** Logs a guest key in to the node. */
    guestLogin: (signer: GuestSigner) => Promise<{ token: string; guest: string; exp: number }>;
    /** Logs the passkey in, keeps its session as the browser's, and notes the passkey. */
    passkeySession: (unlocked: Unlocked) => Promise<GuestSession>;
    /** The passkey this browser last used (base64url id), if it remembers one. */
    rememberedPasskey: () => string | undefined;
    forgetPasskey: () => void;
    /**
     * Leaves for the app as `name`, which is already signed in to it.
     * `grant`: the keys the vault made ready for the app's pages when it
     * made the passkey.
     */
    enterApp: (session: GuestSession, name: string, grant?: SealedGrant) => Promise<void>;
    /** Back to the first screen, saying `notice` there once. */
    firstScreen: (notice?: string) => void;
    /** The account exists and is the visitor's: the first screen logs in to it. */
    logIn: (name: string, notice?: string) => void;
}

/** The provider's handle as a name could be written: lowercase, the allowed characters, a letter first. */
export const nameFromHandle = (handle: string): string =>
    handle
        .toLowerCase()
        .replace(/[^a-z0-9-]/g, "")
        .replace(/^[^a-z]+/, "");

/** What is wrong with the shape of a name, in plain words; nothing if it is right. */
export const nameShapeProblem = (name: string): string | undefined => {
    if (name.length === 0) return "8 to 10 lowercase letters, digits or hyphens, starting with a letter.";
    if (!/^[a-z]/.test(name)) return "A username starts with a letter.";
    if (!/^[a-z0-9-]+$/.test(name)) return "Use lowercase letters, digits and hyphens.";
    if (name.length < 8)
        return `A username is 8 to 10 characters: ${8 - name.length} more needed.`;
    if (name.length > 10)
        return `A username is 8 to 10 characters: ${name.length - 10} too many.`;
    if (name.endsWith("-")) return "A username cannot end with a hyphen.";
    return NAME_RULE.test(name) ? undefined : "That is not a name an account can have.";
};

const signupUrl = (env: SignupEnv) =>
    `${window.location.pathname}?${new URLSearchParams({ app: env.app(), path: env.path, ...enterParams(), signup: "1" })}`;

/**
 * "Continue with <provider>" on the first screen: the throwaway session is
 * made and the visitor goes to the provider.
 */
export const beginSignup = async (env: SignupEnv, provider: { name: string; label: string }) => {
    env.working("One moment");
    const session = await withThrowawayKey(env.guestLogin);
    const secret = bytesToHex(crypto.getRandomValues(new Uint8Array(32)));
    saveSignUp({ token: session.token, exp: session.exp, secret, provider: provider.label });
    const res = await fetch(`${env.siblingOrigin("x-signup")}/oauth/start`, {
        method: "POST",
        headers: { Authorization: `Bearer ${session.token}`, "Content-Type": "application/json" },
        body: JSON.stringify({
            provider: provider.name,
            browser: sha256Hex(secret),
            resume: new URLSearchParams({ app: env.app(), path: env.path, ...enterParams(), signup: "1" }).toString(),
        }),
    });
    const reply = (await res.json().catch(() => ({}))) as { url?: string; error?: string };
    if (!res.ok) {
        await endSignUp();
        throw new Error(reply.error ?? "Something went wrong. Try again.");
    }
    // A provider that answers at once (the development one) has no page.
    // (In place of this page: the provider sends the visitor on to a new load of it.)
    window.location.replace(reply.url ?? signupUrl(env));
};

/** The steps of a sign-up after the provider: `?signup=1`, with the throwaway session. */
export const runSignupStep = async (env: SignupEnv, back?: Returned) => {
    const { $ } = env;
    const signUp = loadSignUp()!;
    const signup = env.siblingOrigin("x-signup");
    const transact = env.siblingOrigin("transact");
    const params = new URLSearchParams(window.location.search);

    const api = async <T>(path: string, body?: unknown): Promise<T> => {
        const res = await fetch(signup + path, {
            method: body === undefined ? "GET" : "POST",
            headers: {
                Authorization: `Bearer ${signUp.token}`,
                ...(body === undefined ? {} : { "Content-Type": "application/json" }),
            },
            body: body === undefined ? undefined : JSON.stringify(body),
        }).catch(() => {
            throw new Error("Could not reach the network. Try again.");
        });
        const text = await res.text();
        let parsed: unknown;
        try {
            parsed = text ? JSON.parse(text) : {};
        } catch {
            parsed = {};
        }
        if (!res.ok) {
            throw Object.assign(
                new Error((parsed as { error?: string }).error ?? "Something went wrong. Try again."),
                { status: res.status },
            );
        }
        return parsed as T;
    };
    const availability = (name: string) =>
        api<{ ok: boolean; problem: string }>(`/check_name?name=${encodeURIComponent(name)}`);

    const leave = async (notice?: string) => {
        await endSignUp();
        env.firstScreen(notice);
    };

    const notice = (message?: string) => {
        const node = $("acct-notice");
        node.hidden = !message;
        node.textContent = message ?? "";
    };

    const steps = (current: 2 | 3) => {
        ($("acct-step-1").parentElement as HTMLElement).hidden = false;
        for (const n of [1, 2, 3]) {
            $(`acct-step-${n}`).classList.toggle("si-done", n < current);
            $(`acct-step-${n}`).classList.toggle("si-current", n === current);
        }
    };

    // ------------------------------------------------------- the name

    let link: LinkInfo;
    let checkSeq = 0;
    let checkTimer: number | undefined;
    let nameOk = false;

    const validate = () => {
        const input = $<HTMLInputElement>("acct-name");
        const button = $<HTMLButtonElement>("acct-create");
        const hint = $("acct-name-hint");
        const value = input.value;
        const say = (text: string, bad = false) => {
            hint.textContent = text;
            hint.classList.toggle("si-bad", bad);
        };
        button.textContent = value ? `Create ${value}` : "Create account";
        button.disabled = true;
        nameOk = false;
        window.clearTimeout(checkTimer);
        const seq = ++checkSeq;
        const problem = nameShapeProblem(value);
        if (problem) return say(problem, value.length > 0);
        say("Checking…");
        checkTimer = window.setTimeout(async () => {
            try {
                const reply = await availability(value);
                if (seq !== checkSeq) return;
                nameOk = reply.ok;
                say(reply.ok ? `${value} is available.` : reply.problem, !reply.ok);
                button.disabled = !reply.ok;
            } catch (e) {
                if (seq !== checkSeq) return;
                say(e instanceof Error ? e.message : "Could not check that name.", true);
            }
        }, 250);
    };

    const showName = (said?: string) => {
        steps(2);
        const from = signUp.provider ? ` on ${signUp.provider}` : "";
        $("acct-title").textContent = "Choose your username";
        $("acct-lede").textContent =
            `You're verified as ${link.handle}${from}. Your username is your account on ${env.rootName}, in every app. ` +
            "It can't be changed later. A passkey is made for it next.";
        for (const id of ["acct-providers", "acct-list", "acct-more"]) $(id).hidden = true;
        $("acct-name-label").textContent = "Username";
        const input = $<HTMLInputElement>("acct-name");
        // What they asked for before, if they are back here; a name this
        // browser's passkey went by on a chain that was started again; and
        // otherwise the provider's handle, as near as a name can be to it.
        const device = loadDevice();
        const carried = device.carriedPasskey ? device.pendingName : undefined;
        if (!input.value) input.value = signUp.name ?? carried ?? nameFromHandle(link.handle);
        $("acct-name-form").hidden = false;
        notice(said);
        env.show("account");
        validate();
        input.focus();
        setLinks($("acct-below"), [
            {
                label: "Not now",
                run: () =>
                    void endSignUp().then(() =>
                        window.location.assign(
                            `${window.location.protocol}//${window.location.host.split(".").slice(1).join(".")}/`,
                        ),
                    ),
            },
            { label: "Back", run: () => void leave() },
        ]);
    };

    /** "Create <name>": the visitor's click, which the passkey is made from. */
    const submit = async () => {
        const name = $<HTMLInputElement>("acct-name").value;
        if (!nameOk || nameShapeProblem(name)) return;
        notice();
        try {
            // Asked again now: a passkey is not made for a name somebody
            // took while this screen was open.
            env.working("Checking that name");
            const reply = await availability(name);
            if (!reply.ok) return showName(`${name} can't be used: ${reply.problem}`);
            signUp.name = name;
            saveSignUp(signUp);
            const resume: Resume = { kind: "signup", name };
            const device = loadDevice();
            // A passkey already made for this very name in this sign-up
            // (the account was not created that time), or the one this
            // browser carried over from before the chain was started
            // again, is used; otherwise one is made, on the vault's page.
            const have =
                device.pendingName === name && device.pendingMade
                    ? device.pendingMade
                    : device.carriedPasskey
                      ? env.rememberedPasskey()
                      : undefined;
            if (have) {
                env.working("Checking your passkey", "Follow the prompt from your device.");
                return await create(name, await readPasskey(fromB64Url(have), resume, false, name));
            }
            env.working("Creating your passkey", "Follow the prompt from your device.");
            // (On the way into an app from its entering page, the vault makes
            // the app's pages their keys in that same visit. Not where this
            // page is in a frame: the last step is another one there.)
            const entering = window.top === window ? newAccountParams(params, env.app()) : {};
            // FINISHED AT THE VAULT (gofractally/psibase#2390): on the way into
            // an app from its entering page, the sign-up service gives a
            // ticket for this sign-up, and the vault's own page does the
            // rest: it makes the passkey and the keys, tells the service's
            // finalise address the public keys, waits for the account, and
            // sends the visitor to the app, signed in. This page is not come
            // back to unless the account was not made (`su_error`). A node
            // that gives no ticket: as before, below.
            if (entering.enter) {
                const ticket = await api<{ ticket?: string }>("/ticket", {}).catch(() => undefined);
                if (ticket?.ticket) {
                    const back = new URL(signupUrl(env), window.location.href);
                    window.location.replace(
                        `${env.siblingOrigin("vault")}/passkey.html?${new URLSearchParams({
                            do: "signup",
                            account: name,
                            app: env.appHost(),
                            path: env.path,
                            ticket: ticket.ticket,
                            tell: `${signup}/finalise`,
                            say: `Your account ${name} is being created on ${env.rootName}. This takes a few seconds.`,
                            enter: entering.enter,
                            return: back.href,
                        })}`,
                    );
                    return await new Promise<never>(() => undefined);
                }
            }
            await makePasskey(name, { isNew: true, fresh: false, entering }, resume);
        } catch (e) {
            showName(e instanceof Cancelled ? undefined : e instanceof Error ? e.message : "Something went wrong. Try again.");
        }
    };

    // ---------------------------------------------------- the account

    /** Waits until queries show `name` with this owner key. */
    const untilVisible = async (name: string, ownerKey: string) => {
        for (let i = 0; i < 40; ++i) {
            const record = await fetchRecord(env.siblingOrigin("auth-sig"), name, signUp.token).catch(
                () => undefined,
            );
            if (record && sameKey(record.owner.key, ownerKey)) return;
            await new Promise((r) => setTimeout(r, 500));
        }
        throw new Error(`${name} was submitted but has not appeared yet. Reload this page in a moment.`);
    };

    /** The passkey for `name` is made: the account is created with its keys, and entered. */
    const create = async (name: string, unlocked: Unlocked, grant?: SealedGrant) => {
        try {
            env.working("Creating your account", `Reserving ${name}`);
            // Which passkey was made for the name, so that if this page
            // does not get to the end, that passkey and no other is the
            // one to use (or to throw away).
            notePending(name, unlocked.credentialId);
            // The account's two public keys, as the vault said them when
            // it made the passkey: all that creating the account needs.
            const keys = await accountKeys(unlocked, name, 0n, 0n);
            try {
                const reply = await api<{ transaction: string }>("/create", {
                    name,
                    owner: keys.owner,
                    active: keys.active,
                });
                await pushPrepared(transact, reply.transaction);
            } catch (e) {
                const now = await availability(name).catch(() => undefined);
                if (now && !now.ok) {
                    // Somebody took the name in the moment between. The
                    // passkey made for it opens nothing and never will: it
                    // is taken out where the browser can.
                    const removed =
                        !!unlocked.made &&
                        (await canDiscardPasskey()) &&
                        (await discardPasskey(unlocked.credentialId).then(
                            () => true,
                            () => false,
                        ));
                    dropPendingName();
                    env.forgetPasskey();
                    signUp.name = undefined;
                    saveSignUp(signUp);
                    $<HTMLInputElement>("acct-name").value = "";
                    return showName(
                        `${name} can't be used any more: ${now.problem} Choose another name and a passkey is made for it.` +
                            (!unlocked.made
                                ? ""
                                : removed
                                  ? ` Your password manager was told to remove the passkey made for ${name}.`
                                  : ` The passkey made for ${name} opens nothing; you can delete it from your password manager.`),
                    );
                }
                throw new Error("The network did not create the account: " + ((e as Error)?.message ?? String(e)));
            }
            await untilVisible(name, keys.owner.key);

            // The account exists. From here on the browser's session is
            // the passkey's own, as after any sign-in, and the throwaway
            // one is given up.
            env.working("Signing you in", `as ${name}`);
            const session = await env.passkeySession(unlocked);
            await endSignUp();
            try {
                await adoptFromVault(env.app(), unlocked, name, keys);
            } catch (e) {
                console.error(e);
                return env.logIn(name, `Your account ${name} exists, but this browser could not be signed in to it. Log in to try again.`);
            }
            rememberOnDevice({ name, ownerSeq: keys.owner.seq, activeSeq: keys.active.seq }, true);
            // The passkey that made the keys is this account's passkey.
            noteCredential(name, unlocked.credentialId);
            // And its vault, made with the passkey, is the account's now.
            await openVault(unlocked, name);
            $("done-detail").textContent = `You're ${name} now`;
            env.show("done");
            await new Promise((r) => setTimeout(r, 900));
            // (`grant` is for this name only. Where the account was not
            // created this is not reached, and it is dropped with this call.)
            await env.enterApp(session, name, grant?.account === name ? grant : undefined);
        } catch (e) {
            showName(e instanceof Error ? e.message : "Something went wrong. Try again.");
        } finally {
            unlocked.wipe();
        }
    };

    // --------------------------------------------------------- wiring

    $<HTMLInputElement>("acct-name").addEventListener("input", (e) => {
        const input = e.target as HTMLInputElement;
        const cleaned = input.value.toLowerCase().replace(/[^a-z0-9-]/g, "");
        if (cleaned !== input.value) input.value = cleaned;
        validate();
    });
    $("acct-name-form").addEventListener("submit", (e) => {
        e.preventDefault();
        void submit();
    });

    try {
        const state = params.get("state");
        const providerError = params.get("provider_error");
        if (state || providerError) {
            // Drop the one-time value from the address bar and history.
            window.history.replaceState(null, "", signupUrl(env));
        }
        if (providerError)
            return await leave(
                providerError === "cancelled" ? "The sign-in was cancelled." : "That sign-in took too long. Try again.",
            );
        if (state) {
            env.working("Checking your sign-in");
            const secret = signUp.secret ?? "";
            signUp.secret = undefined;
            saveSignUp(signUp);
            try {
                await api("/oauth/finish", { state, secret });
            } catch (e) {
                // The provider sign-in has made its account already. Which
                // one is not said to someone who has shown no passkey.
                if ((e as { status?: number }).status === 409)
                    return await leave(
                        `That ${signUp.provider ?? "sign-in"} has an account already. Log in with its username. If its passkey is gone, enter the username and choose "Recover it".`,
                    );
                throw e;
            }
        }
        let status = await api<Status>("/status");
        // A creation this sign-up asked for may still be on its way.
        for (let i = 0; status.link?.pending && !status.link.account && i < 20; ++i) {
            env.working("Creating your account", `Reserving ${status.link.pending}`);
            await new Promise((r) => setTimeout(r, 700));
            status = await api<Status>("/status");
        }
        if (!status.link) return await leave();
        if (status.link.account) {
            // The account was made, and the page did not get to the end
            // (a reload, a closed tab): its passkey signs in to it.
            const name = status.link.account;
            back?.unlocked?.wipe();
            await endSignUp();
            return env.logIn(name);
        }
        if (!status.open) return await leave("This network isn't creating new accounts right now.");
        link = status.link;
        // A passkey was made for the name in this sign-up, the page did
        // not get to the end, and an account has the name now. It may be
        // the visitor's own, created a moment before: only the passkey can
        // say, so the first screen logs in to it. If it is somebody
        // else's, that says so, and what becomes of the passkey.
        const device = loadDevice();
        if (!back && signUp.name && device.pendingName === signUp.name && device.pendingMade) {
            const now = await api<{ ok: boolean; taken?: boolean }>(
                `/check_name?name=${encodeURIComponent(signUp.name)}`,
            ).catch(() => undefined);
            if (now?.taken) {
                await endSignUp();
                return env.logIn(signUp.name);
            }
        }
        // Back from the vault's page, where the account was not made (above).
        const notMade = params.get("su_error") ?? params.get("pk_error");
        if (notMade && !back) {
            window.history.replaceState(null, "", signupUrl(env));
            const why: Record<string, string> = {
                "name-taken": `${signUp.name ?? "That name"} was taken a moment ago. Choose another name.`,
                "name-invalid": "That is not a name an account can have. Choose another name.",
                "not-confirmed": "The network did not confirm the account in time. Try again, or choose another name.",
                unreachable: "The network could not be reached. Try again.",
                closed: "This network isn't creating new accounts right now.",
                "no-funds": "The network cannot pay for new accounts right now. Try again later.",
            };
            if (notMade === "ticket-unknown" || notMade === "ticket-expired" || notMade === "not-verified" || notMade === "refused")
                return await leave("That sign-up ran out of time. Start again.");
            if (notMade === "name-taken" || notMade === "name-invalid") {
                signUp.name = undefined;
                saveSignUp(signUp);
                $<HTMLInputElement>("acct-name").value = "";
            }
            return showName(notMade === "cancelled" ? undefined : (why[notMade] ?? "The account was not created. Try again."));
        }
        if (back?.resume.kind === "signup") {
            if (back.unlocked) return await create(back.resume.name, back.unlocked, back.grant);
            return showName(
                back.error instanceof Cancelled ? undefined : (back.error?.message ?? "Something went wrong. Try again."),
            );
        }
        showName();
    } catch (e) {
        await leave(e instanceof Error ? e.message : "Something went wrong. Try again.");
    }
};
