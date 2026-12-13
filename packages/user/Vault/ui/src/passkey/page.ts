// The vault's page for a passkey (gofractally/psibase#2334, section 8).
//
// A passkey is made for the vault's host and used only on the vault's
// origin. Most uses happen unseen, in the frame Supervisor's sign-in page
// holds (ops.ts). This page is for what a frame cannot do:
//
//   ?do=create&account=<name>[&new=1][&fresh=1]&return=<sign-in page>
//             [&app=<app>&enter=<the entering frame's request>]
//        Makes the passkey for an account. For a NEW account (`new`) the
//        account's vault is made too, and its two public keys are part of
//        what the sign-in page is told (wire.ts `made`): all that creating
//        the account needs. `fresh`: a passkey to take an existing account
//        over, which replaces no other. `app` and `enter`: the sign-up is
//        on the way into an app, from its entering page; the new account's
//        keys for that app's pages are made ready in this same visit
//        (`grantForNew`).
//   ?do=invite&account=<name>&app=<app>&path=<page in the app>&return=<the invite's address>
//        A SIGN-UP, which is always with an invite (invite.ts;
//        gofractally/psibase#2532: every new account enters by one, the
//        node's own sign-up service included, which only makes the invite).
//        In a window the invite service's own page opened: the passkey,
//        the vault and the keys are made; the app's keys are sealed to the
//        one-time key the vault's frame under the app's page left with the
//        node (transit.ts `otk`); the account's sign-in for the app is
//        signed. The window that opened this one is told the name and the
//        two public keys and creates the account with the invite's
//        credential. The new account's first transaction (it takes the
//        gift that waits for it) is signed here and handed to that window
//        to send. Then the sealed keys and the sign-in are left for the
//        app, and the visitor goes there. Nothing of the invite comes
//        here, and a window opened by anybody else is told nothing.
//   ?do=claim&account=<name>
//        AN ACCOUNT THE BOOT LEFT WITHOUT A KEY takes its keys (claim.ts;
//        gofractally/psibase#2529). In a window the node's admin page,
//        `x-admin.<network>`, opened: the passkey, the vault and the keys
//        are made as in a sign-up; that window is told the name and the
//        two public keys, has the node sign the one transaction that gives
//        the account those keys, and answers; the account is then signed
//        in here and the person goes to Home. A window opened by anybody
//        else is told nothing, and nothing is made for it.
//   ?do=get[&credential=<id>][&account=<name>][&ask=1]&return=<sign-in page>
//        Uses a passkey where the browser would not let the frame, or the
//        passkey works with a password, which is typed here and nowhere
//        else.
//   ?do=export&account=<name>&owner=<seq>&active=<seq>&return=<sign-in page>
//        Shows the account's signing (active) key to its holder, as a key
//        file for the command line or a bot, after the passkey is used
//        anew. The key is derived and shown here; it goes to no other page.
//   `create`, `get` and `export` are done only where whoever sent the
//   visitor left a note made of this very address (intent.ts): never on an
//   address alone, and not for one that differs from it in anything.
//   ?do=vault&account=<name>[&fresh=1][&again=1]&return=<a page of this network>
//        Opens the account's vault with its passkey, for the vault's own
//        page or an app that found it locked. `fresh`: the passkey is used
//        anew for one action on the vault's page.
//
// For `create` and `get` the visitor is sent back to Supervisor's sign-in
// page with `pk=<handle>`: the name under which what the passkey unlocked
// is kept here (held.ts). It means nothing to anyone but this origin, and
// only Supervisor's own page can ask anything with it. A failure goes back
// as `pk_error`.
import { rootHost } from "../session";
import * as store from "../store";
import { idOf } from "../session";
import { bytesToHex, signText } from "./account-keys";
import { looksLikeWif, wifDecode } from "./common-lib";
import { fromB64Url, accountOfUserId, userIdFor } from "./labels";
import { exportedKeyPem } from "./account-keys";
import { wifEncode } from "./common-lib";
import { readRecord } from "../cli-login/chain-record";
import { grantFor } from "../enter/make-grant";
import { noteChosen } from "../enter/chosen";
import { decodeRequest, sealFor } from "../enter/transport";
import { NOTED, takeIntent } from "./intent";
import { forgetAccountKey, keepsAccountKey } from "../keystore";
import { peekOtk, put, putFor, putOwnLogin, takeFor } from "../transit";
import { sealedGrantFor } from "../enter/make-grant";
import { LOGIN_SECONDS, type FinaliseCode, type Outcome, createAccount, signedLogin } from "./signup";
import { type Channel, inviteAddress, inviteOrigin, openChannel, readClaim, readOutcome, signedClaim } from "./invite";
import { ADMIN_HOST, CLAIM_TAG, adminOrigin, runClaim } from "./claim";
import { carried } from "./held";
import { activeKeyOf, holdAndDescribe, keepActiveKey, openVaultWith, publicKeys } from "./ops";
import {
    Cancelled,
    type PrfResult,
    Unsupported,
    type Unlocked,
    canDiscardPasskey,
    createPasskey,
    discardPasskey,
    fetchChainId,
    onPasskeyWithoutSecret,
    readPasskey,
    unlockWith,
} from "./passkey";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const query = new URLSearchParams(location.search);
const what = query.get("do");
const account = query.get("account") ?? "";
const ACCOUNT_NAME = /^[a-z][a-z0-9-]{0,17}$/;
const rootName = rootHost().replace(/:\d+$/, "");

/** Where to go back to: Supervisor's sign-in page, or for `vault` any page of this network. */
const back = ((): URL | undefined => {
    try {
        const url = new URL(query.get("return") ?? "");
        const root = rootHost();
        if (url.protocol !== location.protocol) return undefined;
        if (what === "vault") return url.host === root || url.host.endsWith("." + root) ? url : undefined;
        // The vault's own page that gives an app's pages their keys asks for
        // the passkey here too, and is come back to (enter/page.ts).
        if (what === "get" && url.origin === location.origin && url.pathname === "/grant.html") return url;
        // A sign-up with a gift invite is opened by that invite's own page, in a window of its own.
        if (what === "invite") return inviteAddress(url.href, root, location.protocol);
        return url.host === `supervisor.${root}` && url.pathname === "/sign-in.html" ? url : undefined;
    } catch {
        return undefined;
    }
})();

// ---------------------------------------------------------------- screens

const screen = (title: string, lede: string, busy = false) => {
    $("title").textContent = title;
    $("lede").textContent = lede;
    $("busy").hidden = !busy;
    $("notice").hidden = true;
    $("act").hidden = true;
    $("cancel").hidden = true;
    $("fb-keep").hidden = true;
    $("fb-ask").hidden = true;
    $("export").hidden = true;
    $("wait").hidden = true;
    $("lede2").hidden = true;
};

/** One button, and optionally a way out. Resolves when the button is pressed. */
const button = (label: string, cancel?: () => void) =>
    new Promise<void>((resolve) => {
        const act = $<HTMLButtonElement>("act");
        act.textContent = label;
        act.hidden = false;
        act.onclick = () => resolve();
        $("cancel").hidden = !cancel;
        $("cancel").onclick = () => cancel?.();
        act.focus();
    });

const say = (message: string) => {
    $("notice").textContent = message;
    $("notice").hidden = !message;
};

// ------------------------------------------ passkeys that give no secret
//
// Some passkey providers sign but derive no secret (fallback.ts). The vault
// then makes a password that the password manager keeps, and asks for it at
// each use. These are the two screens for that. The password is half of
// what the keys are made from: it is typed here and nowhere else.

let passwordUsed = false;

// Password managers decide a form was submitted successfully when, after its
// submit event, the page moves on (a navigation within the document) and the
// fields are gone from view. The page does move on, so it says so; the field
// keeps its value a little longer for managers that read it late.
const submittedToPasswordManager = (field: HTMLInputElement) => {
    history.replaceState(history.state, "", location.href);
    setTimeout(() => (field.value = ""), 5000);
};

onPasskeyWithoutSecret(async (evidence) => {
    const { secretWithoutPrf } = await import("./fallback");
    passwordUsed = true;
    return secretWithoutPrf(evidence, {
        keep: ({ wif, account: name }) =>
            new Promise<void>((resolve) => {
                screen(
                    "Save your passkey's password",
                    "Your passkey works together with this password: you need both to sign in. Make sure your password manager saves it.",
                );
                const form = $<HTMLFormElement>("fb-keep");
                const key = $<HTMLInputElement>("fb-key");
                const show = $<HTMLButtonElement>("fb-show");
                const copy = $<HTMLButtonElement>("fb-copy");
                $<HTMLInputElement>("fb-keep-name").value = name;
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
                    screen("One moment", "Making your keys on this device.", true);
                    resolve();
                };
                form.hidden = false;
            }),
        ask: () =>
            new Promise<string>((resolve, reject) => {
                const lede = `This passkey works together with a password that this site made when the passkey was created. Look in your password manager for the entry for ${location.hostname} under your name. It is 52 characters and starts with K or L.`;
                screen("Enter your passkey's password", lede);
                const form = $<HTMLFormElement>("fb-form");
                const input = $<HTMLInputElement>("fb-input");
                const name = $<HTMLInputElement>("fb-name");
                // Filled in when it is known, so a password manager matches
                // its entry and never saves one without a name.
                name.value = ACCOUNT_NAME.test(account) ? account : "";
                input.value = "";
                form.onsubmit = (e) => {
                    e.preventDefault();
                    const text = input.value;
                    // The password is one that was made here: 52 characters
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
                        say(
                            `That is not the password this site made for ${name.value || "this passkey"}. It is 52 characters and starts with K or L. Check the entry for ${name.value || location.hostname} in your password manager.`,
                        );
                        input.focus();
                        input.select();
                        return;
                    }
                    submittedToPasswordManager(input);
                    screen("One moment", "Making your keys on this device.", true);
                    resolve(text);
                };
                $("fb-cancel").onclick = () => reject(new Cancelled());
                $("fb-ask").hidden = false;
                (name.value ? input : name).focus();
            }),
    });
});

// --------------------------------------------------------------- leaving

/** The window that opened a sign-up with a gift invite: the invite service's page, or nothing. */
const inviter: Channel | undefined = what === "invite" && back ? openChannel(inviteOrigin(rootHost(), location.protocol)) : undefined;

/** The window that opened a claim: the node's admin page, or nothing (claim.ts says how it proves itself). */
const claimer: Channel | undefined = what === "claim" ? openChannel(adminOrigin(rootHost(), location.protocol), window.opener, CLAIM_TAG) : undefined;

/** A sign-up with a gift invite that ends without an account: the invite's page is told why, and this window goes. */
const endInvite = (code: string) => {
    inviter?.tell("failed", { code });
    window.close();
    // (A browser that does not close it: the visitor is told where to go on.)
    screen("You can close this window", "Go back to the invitation to try again.");
};

const leave = (extra: Record<string, string>, fragment = "") => {
    if (what === "invite") return endInvite(extra.pk_error ?? extra.su_error ?? "failed");
    if (!back) return;
    for (const [name, value] of Object.entries(extra)) back.searchParams.set(name, value);
    if (fragment) back.hash = fragment;
    location.replace(back.href);
};

/**
 * Back to the sign-in page with the handle of what the passkey unlocked.
 * Where the vault's frame under that page does not share this page's
 * storage it asked, before the visitor came here, for it to be carried
 * (`to`: its one-time request): what is held under the handle is sealed to
 * that frame, the sealed text goes back in the address fragment and the
 * sealed one-time key is left with the node for the frame (enter/
 * transport.ts, transit.ts). It stays held here too, for the vault's own
 * page on the way into the app.
 */
const leaveWith = async (handle: string, sealedGrant?: string) => {
    // (The grant for the app's pages, where one was made, goes back in the
    // fragment beside it: `grantForNew`.)
    const grant = sealedGrant ? `vg=${sealedGrant}` : "";
    const request = decodeRequest(query.get("to"));
    if (!request || request.shared) return leave({ pk: handle }, grant);
    const bytes = await carried(handle);
    if (!bytes) return leave({ pk: handle }, grant);
    let fragment = grant;
    try {
        const sealed = await sealFor(request, "passkey", handle, bytes);
        await put("pk", sealed.key);
        fragment = `pkg=${sealed.message}${grant ? `&${grant}` : ""}`;
    } catch (e) {
        // The node did not take it (it has no such route, or refused): then
        // nothing is carried. A frame that shares this page's storage after
        // all (it could not tell before this page had ever been opened in
        // this browser) finds what is held here by its handle; one that does
        // not is told the passkey has to be used again. Nothing is handed
        // over another way.
        console.warn("What the passkey unlocked could not be carried to the sign-in page's frame:", e);
    } finally {
        bytes.fill(0);
    }
    leave({ pk: handle }, fragment);
};

const fail = (e: unknown) => {
    if (e instanceof Cancelled) return leave({ pk_error: "cancelled" });
    console.error(e);
    leave({
        pk_error: e instanceof Unsupported ? "unsupported" : "failed",
        pk_message: e instanceof Error ? e.message : String(e),
    });
};

/**
 * A passkey request, made at once. A browser that wants the visitor's
 * touch first refuses at once: then one button is shown and the request is
 * made from it. A refusal after the browser's own dialog was up is the
 * visitor's.
 */
const withGesture = async <T>(label: string, request: () => Promise<T>, askFirst = false): Promise<T> => {
    for (let pressed = false; ; pressed = true) {
        if (askFirst && !pressed) {
            await button(label, () => fail(new Cancelled()));
            $("act").hidden = true;
            $("cancel").hidden = true;
            continue;
        }
        const began = Date.now();
        try {
            return await request();
        } catch (e) {
            if (!(e instanceof Cancelled) || pressed || Date.now() - began > 400) throw e;
            await button(label, () => fail(new Cancelled()));
            $("act").hidden = true;
            $("cancel").hidden = true;
        }
    }
};

// ----------------------------------------------------------------- flows

/** "This browser already holds <account>": no passkey is made for a name whose vault or signing key is here and is an account's. */
const heldHere = async (): Promise<boolean> => {
    const record = await store.load(await idOf(account)).catch(() => undefined);
    if (record && !record.provisional) return true;
    return !record && (await keepsAccountKey(account).catch(() => false));
};

const create = async () => {
    // (Only on the sign-in page's word for this very address: `start`.)
    const isNew = query.get("new") === "1";
    screen("Creating your passkey", "Follow the prompt from your device.", true);
    $("who").textContent = `For ${account} on ${rootName}`;
    const chain = bytesToHex(await fetchChainId());
    const prf = await withGesture("Create the passkey", () =>
        createPasskey(
            rootName,
            { name: account, displayName: account },
            () => screen("One more touch", "Confirm once more to finish setting up.", true),
            // The passkey says which account it is for. One made to take an
            // account over never replaces a passkey that may still open it.
            userIdFor(account, chain, query.get("fresh") === "1"),
        ),
    );
    screen("One moment", "Making your keys on this device.", true);
    const unlocked = await unlockWith(prf);
    let sealedGrant: string | undefined;
    if (isNew) {
        // A new account's vault is made with its passkey, before the account
        // itself: it is there, unlocked, when the account first reaches an app.
        const made = await openVaultWith(unlocked, account, false, true, await mayStartAgain()).catch((e) => console.warn("The vault was not made:", e));
        if (made === "created") sealedGrant = await grantForNew(unlocked);
    }
    const described = await holdAndDescribe(unlocked, { passwordUsed, made: isNew ? account : undefined });
    await leaveWith(described.handle, sealedGrant);
};

/**
 * Whether a vault that a sign-up left here for this name may be started
 * again with the passkey just made. One that was given up may. But a
 * sign-up that went into an app straight from this page (`grantForNew`)
 * leaves its vault as it was made, with the account's signing key beside
 * it, and the vault's own page, which would have marked it the account's,
 * may not have been come by since. Such a vault is the account's own unless
 * the chain says there is no such account: only then does it go, and the
 * key with it. Where the chain cannot be asked it stays, and is opened as
 * any vault is.
 */
const mayStartAgain = async (): Promise<boolean> => {
    if (!(await keepsAccountKey(account))) return true;
    const record = await store.load(await idOf(account));
    if (!record?.provisional) return true;
    const noSuchAccount = await readRecord(account).then(
        (found) => found === undefined,
        () => false,
    );
    if (noSuchAccount) await forgetAccountKey(account);
    return noSuchAccount;
};

/**
 * A NEW ACCOUNT ON ITS WAY INTO AN APP: the sign-up was begun from the
 * app's entering page, whose request of the vault's frame came with the
 * visitor (`enter`), for the app the sign-in page names (`app`). The vault
 * and the passkey are this visit's, so what the vault's own page would do
 * when the visitor reached it after the account is created (enter/page.ts)
 * is done now, and that visit is not made: the account's signing key, which
 * for a new account is the first of each kind, is put in the vault's key
 * store, and the grant for the app's pages is made and sealed to the
 * request. Nothing is asked: making an account on the way into an app is
 * the visitor's own act, and the passkey they have just made is their word
 * for it. The sign-in page gets the sealed grant in the fragment and passes
 * it on once the account exists; if the account is not created, it is
 * dropped, and opens nothing for any other name (the name is inside it).
 *
 * Only for a vault this visit made (the caller), where no signing key was
 * kept for the name before: anything else is left to the vault's own page,
 * which checks what it finds. Returns nothing where no grant is wanted or
 * one could not be made; the visitor then goes by the vault's page as ever.
 */
const grantForNew = async (unlocked: Unlocked): Promise<string | undefined> => {
    const app = query.get("app") ?? "";
    const request = decodeRequest(query.get("enter"));
    if (!request || request.shared || !ACCOUNT_NAME.test(app) || app === "vault" || app === "supervisor") return undefined;
    if (await keepsAccountKey(account)) return undefined;
    let v: Uint8Array | undefined;
    try {
        v = await store.recall(await idOf(account));
        if (!v) return undefined;
        await keepActiveKey(unlocked, account, 0n, 0n);
        screen("One moment", `Preparing ${account}'s keys for ${app}.${rootName}.`, true);
        return await grantFor(v, request, account, app);
    } catch (e) {
        // (The node did not take the sealed one-time key, or the key could
        // not be kept: nothing is handed over another way.)
        console.warn("The keys were not made ready for the app's pages:", e);
        return undefined;
    } finally {
        v?.fill(0);
    }
};

// ------------------------------------------------- a sign-up finished here

const WORDS: Record<FinaliseCode, (name: string) => string> = {
    "name-taken": (name) => `${name} was taken a moment ago. Choose another name: a passkey is made for it.`,
    "name-invalid": (name) => `${name} is not a name an account can have. Choose another name.`,
    "ticket-unknown": () => "This sign-up is not known to the network any more. Start again.",
    "ticket-expired": () => "This sign-up ran out of time. Start again.",
    "not-verified": () => "The sign-up was not completed with the sign-up service. Start again.",
    closed: () => "This network isn't creating new accounts right now.",
    "no-funds": () => "The network cannot pay for new accounts right now. Try again later.",
    "not-confirmed": (name) => `The network did not confirm ${name} in time. Nothing was lost: try again, or choose another name.`,
    "other-browser": () => "This sign-up was started in another browser; start again here.",
    unreachable: () => "The sign-up service could not be reached. Check your connection and try again.",
    refused: () => "The sign-up service refused the request. Start again.",
};

/** Back to the page that sent the visitor, saying why: the same sign-up goes on there, under its ticket. */
const backWith = (code: string) => {
    if (what === "invite") return endInvite(code);
    if (!back) return;
    back.searchParams.set("su_error", code);
    location.replace(back.href);
};

/**
 * The words the vault has for the visitor while the account is made, and,
 * apart from them and marked as another host's, what the sign-up service
 * says (`say` in the address, then each status line of its answer).
 */
const waiting = (name: string, host: string, said: string) => {
    screen(`Creating ${name}`, "Your keys were made on this device. The network is creating the account.", true);
    $("said-by").textContent = `${host} says:`;
    $("said").textContent = said;
    $("said-box").hidden = !said;
    $("wait").hidden = false;
};

/** Tells the password manager that a passkey made here opens nothing, where the browser has a way to. True if it was told. */
const dropPasskey = async (credentialId: string): Promise<boolean> => {
    if (!canDiscardPasskey()) return false;
    await discardPasskey(credentialId);
    return true;
};

/**
 * A sign-up: with a gift invite, as every sign-up is (invite.ts). `via`: the
 * window that opened this one, the invite's own page, which is asked where
 * the sign-up stands and told the keys.
 */
const signUp = async (via: Channel) => {
    const app = query.get("app") ?? "";
    const path = query.get("path") ?? "/";
    if (!ACCOUNT_NAME.test(app) || app === "vault" || app === "supervisor" || !path.startsWith("/") || path.startsWith("//"))
        return screen("Nothing to do here", "This page is reached from signing up.");
    const tellHost = back?.hostname ?? "";
    /** Who creates the account: asked where the sign-up stands (`body` without keys), or told the keys. */
    const finaliseWith = async (body: { name?: string; owner?: unknown; active?: unknown }): Promise<Outcome> =>
        readOutcome(await via.ask(body.name ? "create" : "standing", { ...body, name: account }));
    const appEntry = (arrived: boolean) =>
        `${location.protocol}//${app}.${rootHost()}/common/enter?${new URLSearchParams({ path, ...(arrived ? { arrived: "1" } : {}) })}`;
    $("who").textContent = `For ${account} on ${rootName}`;

    // NO PASSKEY ON AN ADDRESS ALONE. A passkey made for a name takes the place of the one a passkey manager keeps
    // for that name, so before any is made: this browser must not already hold the account (its vault or its
    // signing key is here), and the invite's page must say the sign-up is one that can go on.
    if (await heldHere()) {
        via.tell("failed", { code: "held-here" });
        return screen("You already have this account", `${account} is in this browser. Log in with its passkey; a new one is not made for it here.`);
    }
    const standing = await finaliseWith({});
    // (The invite's page says whether the invite is open and the name free; anything else is its to show.)
    if (standing.created || standing.code !== "not-confirmed") return endInvite(standing.created ? "refused" : standing.code);

    // The one-time key of the vault's frame under the app's page: where
    // that frame left it (it stays there until the account exists), or, in
    // a browser that kept no cookie for it, as the address carries it.
    const request = decodeRequest((await peekOtk(app)) ?? query.get("enter"));

    screen("Creating your passkey", "Follow the prompt from your device.", true);
    const chain = bytesToHex(await fetchChainId());
    let prf: PrfResult;
    try {
        prf = await withGesture("Create the passkey", () =>
            createPasskey(
                rootName,
                { name: account, displayName: account },
                () => screen("One more touch", "Confirm once more to finish setting up.", true),
                userIdFor(account, chain, false),
            ),
        );
    } catch (e) {
        if (e instanceof Cancelled) return backWith("cancelled");
        throw e;
    }
    screen("One moment", "Making your keys on this device.", true);
    const unlocked = await unlockWith(prf);
    let sealed: { message: string; key: string } | undefined;
    let login: string;
    const credentialId = unlocked.credentialId;
    // The passkey's GUEST key (what a sign-in page's passkey step logs in with: an identity of this passkey that names
    // no account). Kept until the account exists, to sign one guest login for the supervisor; wiped then.
    const guestKey = unlocked.guest.publicKey;
    const guestSecret = unlocked.guest.secret.slice();
    let keys: ReturnType<typeof publicKeys>;
    // (With a gift invite: the active key once more, for the account's first transaction; wiped when that is signed.)
    let firstKey: Uint8Array | undefined;
    try {
        keys = publicKeys(unlocked, account, 0n, 0n);
        // The account's vault, made with its passkey before the account
        // itself, and its signing key beside it (as `create` does).
        const made = await openVaultWith(unlocked, account, false, true, await mayStartAgain());
        if (made !== "created") throw new Error(`This browser already has a vault for ${account}.`);
        await keepActiveKey(unlocked, account, 0n, 0n);
        if (request && !request.shared) {
            const v = await store.recall(await idOf(account));
            if (v) {
                try {
                    sealed = await sealedGrantFor(v, request, account, app);
                } finally {
                    v.fill(0);
                }
            }
        }
        const active = activeKeyOf(unlocked, account, 0n, 0n);
        try {
            login = await signedLogin(account, app, keys.active.key, active);
            firstKey = active.slice();
        } finally {
            active.fill(0);
        }
    } finally {
        unlocked.wipe();
    }
    const signedAt = Date.now();

    // The invite's page is told the public keys, and this page waits.
    const ask = async (body: { name?: string; owner?: unknown; active?: unknown }) => {
        waiting(account, tellHost, "");
        return finaliseWith(body);
    };
    // (A lost connection: the invite's page is asked where the sign-up stands. Asking again for a creation the
    // network did not confirm in time is the invite page's, with the invite's credential: signup.ts `createAccount`.)
    const make = () =>
        createAccount(
            () => ask({ name: account, owner: keys.owner, active: keys.active }),
            () => ask({}),
            { again: false },
        );
    let outcome = await make();
    for (;;) {
        if (outcome.created) break;
        const code = outcome.code;
        const again = code === "not-confirmed" || code === "unreachable";
        if (!again) {
            firstKey?.fill(0);
            // The passkey and the vault made for this name open nothing and never will: the password manager is
            // told to drop the passkey where the browser can tell it, and the visitor is told to where it cannot.
            await forgetAccountKey(account).catch(() => undefined);
            const removed = await dropPasskey(credentialId);
            screen("The account was not created", `${WORDS[code](account)} ${removed ? `Your password manager was told to remove the passkey made for ${account}.` : `The passkey made for ${account} opens nothing; you can delete it from your password manager.`}`);
            await button(code === "name-taken" || code === "name-invalid" ? "Choose another name" : "Back");
            return backWith(code);
        }
        screen("The account was not created", WORDS[code](account));
        // Once more with the same keys, or back to the name with the same ticket.
        const chosen = await new Promise<"again" | "back">((resolve) => {
            void button("Try again", () => resolve("back")).then(() => resolve("again"));
            $("cancel").textContent = "Choose another name";
        });
        $("cancel").textContent = "Cancel";
        if (chosen === "back") {
            firstKey?.fill(0);
            await forgetAccountKey(account).catch(() => undefined);
            await dropPasskey(credentialId);
            return backWith(code);
        }
        outcome = await make();
    }

    // The account exists, with this passkey's keys: the vault is its own.
    screen("One moment", `Taking you to ${app}.${rootName} as ${account}.`, true);
    await store.confirm(await idOf(account));
    // WITH A GIFT INVITE: the account's first transaction, by which it takes the gift that waits for it. The
    // invite's page says which two actions; they are signed here and handed back for it to send. If any of it
    // fails the gift goes on waiting for the account, which takes it in its wallet: the sign-up goes on.
    if (firstKey) {
        try {
            const claim = readClaim(await via.ask("claim", {}, 20_000));
            if (claim) await via.ask("send", { transaction: await signedClaim(account, claim, keys.active.key, firstKey) }, 30_000);
        } catch (e) {
            console.warn("The gift was not taken:", e);
        } finally {
            firstKey.fill(0);
        }
        via.tell("done");
    }
    // What waits for the app's pages: the sealed keys with their sealed
    // one-time key, and the sign-in, if it is still good when it gets
    // there. Without either, the app's entering page takes the visitor
    // through signing in, which their new passkey does.
    await takeFor("otk", app);
    // (Making an account on the way into an app is the visitor's choice of it for that app: enter/chosen.ts.)
    await noteChosen(app, account).catch(() => undefined);
    const keysLeft = !sealed || (await putFor("keys", app, `${sealed.message}.${sealed.key}`));
    const fresh = Date.now() - signedAt < (LOGIN_SECONDS - 20) * 1000;
    const loginLeft = fresh && (await putFor("login", app, `${account}.${login}`));
    // FOR THE SUPERVISOR: a guest login signed by the passkey's guest key, as its sign-in pages make one where the
    // passkey is used: public material and one signature, good for two minutes (the node takes none that ends
    // later). The supervisor's frame at the app exchanges it for the guest's session, which names no account: its
    // own requests and the network-wide visitor identity go under that, never under an account. With which
    // passkey made the account, for the supervisor's record of it.
    try {
        const exp = Math.floor(Date.now() / 1000) + 110;
        const named: unknown = await fetch("/common/rootdomain", { cache: "no-store" }).then((r) => (r.ok ? r.json() : undefined));
        if (typeof named === "string" && named) await putOwnLogin([account, guestKey, exp, signText(`psibase guest login\n${named}\n${exp}`, guestSecret), credentialId].join("."));
    } catch (e) {
        console.warn("The guest login was not left for the supervisor:", e);
    } finally {
        guestSecret.fill(0);
    }
    location.replace(appEntry(keysLeft && loginLeft));
};

// ------------------------------------------- an account claimed after a boot

/** The dock (packages/user/Home): where somebody who has just claimed their account lands. */
const HOME = "home";

/**
 * The account the boot left without a key takes this passkey's keys
 * (claim.ts has the steps and says who the opener is; this is what is on
 * the screen, and what a sign-up does with the passkey once it is made).
 */
const claim = async () => {
    $("who").textContent = `@${account} on ${rootName}`;
    await runClaim<Unlocked>({
        account,
        network: rootName,
        via: claimer,
        framed: window.top !== window.self,
        // (auth-sig's record of the name, the one thing this host may read of another service.)
        hasKeys: () =>
            readRecord(account).then(
                (found) => found !== undefined,
                () => undefined,
            ),
        heldHere,
        unlock: async () => {
            for (let cancelled = false; ; cancelled = true) {
                screen(
                    `Your account on ${rootName}`,
                    `This makes the passkey for your account on ${rootName}: @${account}. It is you on this network: you sign in to its apps with it and it signs what you do, from any device, through whichever node you reach the network.`,
                );
                $("lede2").textContent = `It is not this node's admin passkey, which you made a moment ago on ${ADMIN_HOST}.${rootName}. That one unlocks this one machine's keys. There are two so that running this node and being @${account} can change hands separately: another administrator can take over the node, and your account stays yours.`;
                $("lede2").hidden = false;
                if (cancelled) say("The passkey was not made. Nothing was changed.");
                await button("Create my account passkey");
                screen("Creating your passkey", "Follow the prompt from your device.", true);
                const chain = bytesToHex(await fetchChainId());
                let prf: PrfResult;
                try {
                    prf = await createPasskey(
                        rootName,
                        { name: account, displayName: account },
                        () => screen("One more touch", "Confirm once more to finish setting up.", true),
                        userIdFor(account, chain, false),
                    );
                } catch (e) {
                    if (e instanceof Cancelled) continue;
                    throw e;
                }
                screen("One moment", "Making your keys on this device.", true);
                const unlocked = await unlockWith(prf);
                try {
                    // The account's vault and its signing key beside it, as a sign-up makes them.
                    const made = await openVaultWith(unlocked, account, false, true, await mayStartAgain());
                    if (made !== "created") throw new Error(`This browser already has a vault for ${account}.`);
                    await keepActiveKey(unlocked, account, 0n, 0n);
                } catch (e) {
                    unlocked.wipe();
                    throw e;
                }
                return unlocked;
            }
        },
        waiting: () =>
            screen(
                `Claiming @${account}`,
                `Your keys were made on this device, and this node's admin page was given the two public keys. Go back to the admin page (${ADMIN_HOST}.${rootName}) and confirm there with the node's admin passkey. This window goes on by itself.`,
                true,
            ),
        failed: async (words) => {
            screen("The account was not claimed", `${words} Your passkey is kept: trying again does not make another.`);
            await button("Try again");
        },
        refuse: (words) => screen("Nothing was made", words),
        signIn: async (unlocked) => {
            try {
                screen("One moment", `Taking you to ${rootName} as @${account}.`, true);
                // The account has this passkey's keys: the vault is its own.
                await store.confirm(await idOf(account));
                const keys = publicKeys(unlocked, account, 0n, 0n);
                const active = activeKeyOf(unlocked, account, 0n, 0n);
                let loginLeft = false;
                try {
                    // (Signed now, after the claim is in a block: a sign-in is good for five minutes.)
                    const login = await signedLogin(account, HOME, keys.active.key, active);
                    await noteChosen(HOME, account).catch(() => undefined);
                    loginLeft = await putFor("login", HOME, `${account}.${login}`);
                } catch (e) {
                    // Home's entering page then takes the person through signing in, which the new passkey does.
                    console.warn("The sign-in was not left for Home:", e);
                } finally {
                    active.fill(0);
                }
                // For the supervisor: a guest login of this passkey, as after a sign-up (`signUp`).
                try {
                    const exp = Math.floor(Date.now() / 1000) + 110;
                    const named: unknown = await fetch("/common/rootdomain", { cache: "no-store" }).then((r) => (r.ok ? r.json() : undefined));
                    if (typeof named === "string" && named)
                        await putOwnLogin([account, unlocked.guest.publicKey, exp, signText(`psibase guest login\n${named}\n${exp}`, unlocked.guest.secret), unlocked.credentialId].join("."));
                } catch (e) {
                    console.warn("The guest login was not left for the supervisor:", e);
                }
                claimer?.tell("done");
                location.replace(`${location.protocol}//${HOME}.${rootHost()}/common/enter?${new URLSearchParams({ path: "/", ...(loginLeft ? { arrived: "1" } : {}) })}`);
            } finally {
                unlocked.wipe();
            }
        },
    });
};

const withExisting = async () => {
    screen("Checking your passkey", "Follow the prompt from your device.", true);
    const credential = query.get("credential");
    const prf: PrfResult = await withGesture(
        "Use your passkey",
        () => readPasskey(credential ? fromB64Url(credential) : undefined),
        query.get("ask") === "1",
    );
    screen("One moment", "Making your keys on this device.", true);
    const described = await holdAndDescribe(await unlockWith(prf), { passwordUsed });
    await leaveWith(described.handle);
};

/**
 * The account's signing key as an ordinary key file (gofractally/
 * psibase#2275, use case U10). It is derived again from the passkey, shown
 * on this page while it is open, and stored nowhere. The owner key is not
 * shown: a copy of it in a file would outlive the moment the passkey was
 * used, which is the one thing it must not do.
 */
const exportActive = async () => {
    const seq = (name: string) => {
        const text = query.get(name) ?? "";
        if (!/^\d{1,20}$/.test(text)) throw new Error("This page is reached from your accounts.");
        return BigInt(text);
    };
    const ownerSeq = seq("owner");
    const activeSeq = seq("active");
    $("who").textContent = `${account} on ${rootName}`;
    screen("Confirm with your passkey", `Showing the signing key of ${account}.`, true);
    const record = await store.load(await idOf(account));
    const known = record?.wrappers.length === 1 ? record.wrappers[0].credentialId : undefined;
    const unlocked = await unlockWith(await withGesture("Use your passkey", () => readPasskey(known)));
    let wif: string;
    let pem: string;
    try {
        const active = activeKeyOf(unlocked, account, ownerSeq, activeSeq);
        wif = wifEncode(active);
        pem = exportedKeyPem(active);
        active.fill(0);
    } finally {
        unlocked.wipe();
    }
    const file = `${account}.active.pem`;
    screen(`Signing key of ${account}`, "");
    $("export-wif").textContent = wif;
    $("export-warn").textContent =
        `Anyone with this key can act as ${account}: send transactions and sign in. It cannot change the owner key or the recovery partner, and it stops working when you choose "Sign out other devices". This is signing key number ${activeSeq}.`;
    $("export-command").textContent = `psibase push -a ${location.protocol}//${rootHost()} -s ${file} actions.json\n\n(${file} can be the downloaded key file, or a file holding the key text above)`;
    const copy = $<HTMLButtonElement>("export-copy");
    copy.onclick = () =>
        void navigator.clipboard.writeText(wif).then(
            () => (copy.textContent = "Copied"),
            () => (copy.textContent = "Could not copy"),
        );
    $("export-download").onclick = () => {
        const url = URL.createObjectURL(new Blob([pem], { type: "application/x-pem-file" }));
        const link = document.createElement("a");
        link.href = url;
        link.download = file;
        document.body.append(link);
        link.click();
        link.remove();
        // The download has its own copy by now.
        setTimeout(() => URL.revokeObjectURL(url), 10_000);
        $("export-saved").textContent = `Saved as ${file}. Keep it somewhere only you can read.`;
        $("export-saved").hidden = false;
    };
    $("export-done").onclick = () => {
        $("export-wif").textContent = "";
        if (back) location.replace(back.href);
    };
    $("export").hidden = false;
};

/** The vault's own unlock: nothing goes back but the visitor. */
const openVault = async () => {
    const fresh = query.get("fresh") === "1";
    const done = back?.href ?? `/?${new URLSearchParams({ account })}`;
    $("who").textContent = `${account} on ${rootName}`;
    const stop = async (title: string, detail: string, again: boolean) => {
        screen(title, detail);
        if (again) {
            await button("Use your passkey", back ? () => location.replace(back.href) : undefined);
            return attempt();
        }
        if (back) {
            await button("Back");
            location.replace(back.href);
        }
    };
    const attempt = async (): Promise<void> => {
        let unlocked: Unlocked | undefined;
        try {
            screen("Opening your vault", `Confirm with the passkey for ${account}.`, true);
            const record = await store.load(await idOf(account));
            // The passkeys this vault is wrapped for, where there is one.
            const known = record?.wrappers.length === 1 ? record.wrappers[0].credentialId : undefined;
            // If the passkey the vault was made with is not on this
            // device (the account's passkey was replaced since), the
            // visitor picks from what the device has, and is told below
            // what that passkey can and cannot do here.
            unlocked = await unlockWith(
                await withGesture("Use your passkey", () =>
                    readPasskey(known).catch((e) => {
                        if (!known || !(e instanceof Cancelled)) throw e;
                        return readPasskey();
                    }),
                ),
            );
            if (!record) {
                // No vault here yet (a new browser, or one being restored
                // from its file): it is made for the passkey that says it
                // is this account's. An existing vault needs no such word:
                // only its own passkey opens it.
                const says = accountOfUserId(unlocked.userId, bytesToHex(unlocked.chainId));
                if (!says || says.account !== account)
                    return await stop("Not this account's passkey", `That passkey is not ${account}'s.`, true);
            }
            try {
                await openVaultWith(unlocked, account, fresh);
            } catch (e) {
                if (e instanceof Error && e.message === "wrong-passkey")
                    return await stop(
                        "The vault was not opened",
                        `${account}'s vault in this browser was made with an earlier passkey of the account. It can be restored from its backup file.`,
                        false,
                    );
                throw e;
            }
            if (query.get("again") === "1" && back) {
                // Sent here because something on that page needed the
                // account's signature while its vault was locked. That was
                // not sent, and the page cannot carry it on by itself (it
                // is loaded anew): the visitor is told to do it again.
                screen(
                    "Your vault is unlocked",
                    `What you were doing on ${back.hostname} was not sent, because the vault was locked. Go back and do it again: your passkey will not be asked for.`,
                );
                await button(`Back to ${back.hostname}`);
            }
            location.replace(done);
        } catch (e) {
            if (e instanceof Cancelled) return stop("Open your vault", `Your passkey for ${account} opens it.`, true);
            console.error(e);
            return stop("The vault was not opened", e instanceof Error ? e.message : String(e), true);
        } finally {
            unlocked?.wipe();
        }
    };
    await attempt();
};

const start = async () => {
    void store.markOwnPage();
    $("host").textContent = location.hostname;
    $("brand-host").textContent = location.hostname;
    document.title = `Vault · ${rootName}`;
    const nothing = () => screen("Nothing to do here", "This page is reached from signing in, from the vault or from an app.");
    if (!window.PublicKeyCredential || !navigator.credentials) {
        if (back && what !== "vault")
            return leave({ pk_error: "unsupported", pk_message: "Signing in here uses a passkey, and this browser doesn't offer them." });
        return screen("This browser has no passkeys", "Current versions of Safari, Chrome and Edge work, on a device with a screen lock.");
    }
    if (what === "vault") return ACCOUNT_NAME.test(account) ? openVault() : nothing();
    // A claim has its own word, as a sign-up has: the window that opened this one, which must be the node's admin
    // page and must answer before anything is made (claim.ts).
    if (what === "claim") {
        if (!ACCOUNT_NAME.test(account)) return nothing();
        try {
            return await claim();
        } catch (e) {
            console.error(e);
            claimer?.tell("failed", { code: "failed" });
            return screen("The account was not claimed", `${e instanceof Error ? e.message : String(e)} Go back to the node's admin page to try again.`);
        }
    }
    if (!back) return nothing();
    // A PASSKEY IS MADE, USED FOR ANOTHER PAGE, OR A KEY SHOWN ONLY ON THE WORD OF WHOEVER SENT THE VISITOR, AND ONLY
    // FOR THIS VERY ADDRESS (intent.ts): an address alone, which any page can send a visitor to, does none of it, and
    // neither does one that differs in any parameter from the one the note was made of. The note is taken first,
    // whatever comes of it. (A sign-up has its own word: the window that opened this one, the invite's page, `signUp`.)
    if (what !== null && NOTED.has(what) && !(await takeIntent(query)))
        return screen("Nothing to do here", "This page is reached from signing in, when a passkey is to be made or used. Go back to where you were and try again.");
    try {
        if (what === "create" && ACCOUNT_NAME.test(account)) await create();
        else if (what === "invite" && ACCOUNT_NAME.test(account)) {
            if (!inviter) return screen("Nothing to do here", "This page is reached from an invitation. Open your invitation's link and start there.");
            await signUp(inviter);
        }
        else if (what === "get") await withExisting();
        else if (what === "export" && ACCOUNT_NAME.test(account)) await exportActive();
        else nothing();
    } catch (e) {
        fail(e);
    }
};

void start();
