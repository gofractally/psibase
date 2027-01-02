// The vault's page for a passkey (gofractally/psibase#2334, section 8).
//
// A passkey is made for the vault's host and used only on the vault's
// origin. Most uses happen unseen, in the frame Supervisor's sign-in page
// holds (ops.ts). This page is for what a frame cannot do:
//
//   ?do=create&account=<name>[&new=1][&fresh=1]&return=<sign-in page>
//        Makes the passkey for an account. For a NEW account (`new`) the
//        account's vault is made too, and its two public keys are part of
//        what the sign-in page is told (wire.ts `made`): all that creating
//        the account needs. `fresh`: a passkey to take an existing account
//        over, which replaces no other. NO APP IS NAMED HERE and nothing is
//        made for one: an app's pages get a new account's keys on the
//        vault's own page on the way in (enter/page.ts), or in a sign-up
//        (`do=invite`, below).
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
//        credential. Then the sealed keys and the sign-in are left for
//        the app, that window is told so, and the visitor goes there.
//        Nothing is signed for the account once it exists. Nothing of the
//        invite comes here, and a window opened by anybody else is told
//        nothing.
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
//        anew for one action on the vault's page, which asks by its own
//        note (../go-mark.ts); in an address alone it says nothing.
//        WHERE THIS BROWSER KEEPS NO VAULT OF THE ACCOUNT, one is made only
//        with what makes the key the chain names for the account (or from
//        what is held from the vault's backup file), and where the node
//        refuses to be asked, nothing is asked of the visitor (`openVault`).
//
//   `other=1` on any of them: whoever sent the visitor says they chose "Other options" there. The account's secret
//        key is asked for at once, in place of the passkey, and no passkey is asked for unless they go back to it
//        (`obtain`, secret-key.ts). The same link is on this page wherever it waits for a passkey.
//
// For `create` and `get` the visitor is sent back to Supervisor's sign-in
// page with `pk=<handle>`: the name under which what the passkey unlocked
// is kept here (held.ts). It means nothing to anyone but this origin, and
// only Supervisor's own page can ask anything with it. A failure goes back
// as `pk_error`; where a NEW account's passkey was refused for its name,
// one word beside it says why (`pk_cause`: `taken`, the name is an
// account's; `not-read`, the chain did not say; `held`, this browser holds
// the name already).
import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { rootHost } from "../session";
import { here } from "../place";
import * as store from "../store";
import { idOf } from "../session";
import { bytesToHex, signText } from "./account-keys";
import { fromB64Url, userIdFor } from "./labels";
import { exportedKeyPem } from "./account-keys";
import { wifEncode } from "./common-lib";
import { readRecord } from "../cli-login/chain-record";
import { noteChosen } from "../enter/chosen";
import { epochs } from "../enter/epoch";
import { takeAsked } from "../go-mark";
import { decodeRequest, sealFor } from "../enter/transport";
import { NOTED, takeIntent } from "./intent";
import { toSignIn, toVaultPage, wayOn } from "./way-on";
import { forgetAccountKey, keepsAccountKey } from "../keystore";
import { ownPageStarts } from "../own-page";
import { put, putFor, putOwnLogin, waitingOtk } from "../transit";
import { sealedGrantFor } from "../enter/make-grant";
import { LOGIN_SECONDS, type FinaliseCode, type Outcome, asksAgain, createAccount, signedLogin } from "./signup";
import { type Channel, inviteAddress, inviteOrigin, openChannel, readOutcome } from "./invite";
import { askCheckers, askHead, cannotSignHere, headReader, noNewPasskey } from "./signing";
import { appOnTheWay } from "./app";
import { carried } from "./held";
import { askName } from "./name-asked";
import { namedPasskey } from "./named-passkey";
import { activeKeyOf, beginUnlock, holdAndDescribe, keepActiveKey, openVaultWith, publicKeyBytes, publicKeys, unlockBegins } from "./ops";
import { ownLoginText } from "./own-login";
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
import { WORDS as KEY_WORDS, gatedForm, keyScreenWords, passkeyOrKey, secretKeyForm } from "./secret-key";
import { notOpenedTitle, ownUnlockNotAsked, ownUnlockSays, signUpWords, unlockWords } from "../opened-with-words";
import { type Asked, wayAsked } from "./way-asked";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const query = new URLSearchParams(location.search);
const what = query.get("do");
const account = query.get("account") ?? "";
const ACCOUNT_NAME = accountNamePattern;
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
        // A sign-up with an invite is opened by that invite's own page, in a window of its own.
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
    $("act").hidden = true;
    $("cancel").hidden = true;
    $("fb-keep").hidden = true;
    $("fb-ask").hidden = true;
    $("export").hidden = true;
    $("other").hidden = true;
    // (Out of view, and still in the page: a password manager that reads a form late finds the key's form as it was
    // sent. Its field is emptied a little after: `submittedToPasswordManager`.)
    $("sk").hidden = true;
    $("wait").hidden = true;
    $("why").hidden = true;
};

/** Under the screen's words: what the chain said, behind "Details" (closed), as text. */
const showWhy = (detail: string | undefined) => {
    const why = $<HTMLDetailsElement>("why");
    why.open = false;
    $("why-text").textContent = detail ?? "";
    why.hidden = !detail;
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

/**
 * A screen that does nothing more, WITH A WAY ON (way-on.ts): the person is
 * never left with words alone. Back to where the address says they came
 * from, where the page accepts that; otherwise to the network's own address.
 */
const stuck = (title: string, lede: string) => {
    screen(title, lede);
    const on = wayOn(back, what, rootHost(), location.protocol);
    void button(on.label).then(() => location.replace(on.href));
};

// ------------------------------------------ passkeys that give no secret
//
// Some passkey providers sign but derive no secret (fallback.ts). The vault
// then makes a password that the password manager keeps, and asks for it at
// each use. These are the two screens for that. The password is what the
// keys are made from: it is typed here and nowhere else.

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
    const { secretWithoutPrf, whyNotPassword } = await import("./fallback");
    passwordUsed = true;
    return secretWithoutPrf(evidence, {
        keep: ({ password, account: name }) =>
            new Promise<void>((resolve) => {
                screen(
                    "Save your passkey's password",
                    "Your passkey works together with this password. Make sure your password manager saves it: anyone who has it can use your account.",
                );
                const form = $<HTMLFormElement>("fb-keep");
                const key = $<HTMLInputElement>("fb-key");
                const show = $<HTMLButtonElement>("fb-show");
                const copy = $<HTMLButtonElement>("fb-copy");
                $<HTMLInputElement>("fb-keep-name").value = name;
                key.type = "password";
                key.value = password;
                // Not read-only (some password managers skip read-only
                // fields), but not editable either.
                key.oninput = () => (key.value = password);
                show.textContent = "Show";
                show.onclick = () => {
                    const hidden = key.type === "password";
                    key.type = hidden ? "text" : "password";
                    show.textContent = hidden ? "Hide" : "Show";
                };
                copy.textContent = "Copy";
                copy.onclick = () =>
                    void navigator.clipboard.writeText(password).then(
                        () => (copy.textContent = "Copied"),
                        () => (copy.textContent = "Could not copy"),
                    );
                form.onsubmit = (e) => {
                    e.preventDefault();
                    key.type = "password";
                    submittedToPasswordManager(key);
                    screen("One moment", "Making your keys.", true);
                    resolve();
                };
                form.hidden = false;
            }),
        ask: () =>
            new Promise<string>((resolve, reject) => {
                const lede = `This passkey works together with a password that this site made when the passkey was created. Look in your password manager for the entry for ${location.hostname} under your name.`;
                screen("Enter your passkey's password", lede);
                const input = $<HTMLInputElement>("fb-input");
                const name = $<HTMLInputElement>("fb-name");
                // Filled in when it is known, so a password manager matches
                // its entry and never saves one without a name.
                name.value = ACCOUNT_NAME.test(account) ? account : "";
                input.value = "";
                // The password is one that was made here. Anything else is
                // a slip (a wrong entry filled in, part of it lost in a
                // copy): the button is off and why is said beside it, here,
                // where another entry can be chosen (secret-key.ts
                // `gatedForm`).
                gatedForm(
                    { form: $<HTMLFormElement>("fb-form"), field: input, go: $("fb-go"), why: $("fb-why") },
                    (text) => whyNotPassword(text, name.value || "this passkey", name.value || location.hostname),
                    (text) => {
                        submittedToPasswordManager(input);
                        screen("One moment", "Making your keys.", true);
                        resolve(text);
                    },
                );
                $("fb-cancel").onclick = () => reject(new Cancelled());
                $("fb-ask").hidden = false;
                (name.value ? input : name).focus();
            }),
    });
});

// --------------------------------------------------------------- leaving

/** The window that opened a sign-up with an invite: the invite service's page, or nothing. */
const inviter: Channel | undefined = what === "invite" && back ? openChannel(inviteOrigin(rootHost(), location.protocol)) : undefined;

/** A sign-up with an invite that ends without an account: the invite's page is told why, and this window goes. */
const endInvite = (code: string) => {
    inviter?.tell("failed", { code });
    window.close();
    // (A browser that does not close it: the visitor is told where to go on. One sentence for every code: what can
    // be done is the invitation's page to say, by the failure's kind.)
    screen("You can close this window", "Go back to the invitation.");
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
const leaveWith = async (handle: string) => {
    const request = decodeRequest(query.get("to"));
    if (!request || request.shared) return leave({ pk: handle });
    const bytes = await carried(handle);
    if (!bytes) return leave({ pk: handle });
    let fragment = "";
    try {
        const sealed = await sealFor(request, "passkey", handle, bytes);
        await put("pk", sealed.key);
        fragment = `pkg=${sealed.message}`;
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

// ------------------------------------------ another way than a passkey
//
// THE ACCOUNT'S SECRET KEY, TYPED (secret-key.ts): behind a small "Other options" link wherever this page waits for
// a passkey, and asked for at once where whoever sent the visitor says they chose it there (`other=1`). What is
// typed is this network's seed itself (account-keys.ts), and everything made from it is the same. A visitor who
// never presses the link is asked for their passkey exactly as before.

/** A secret key was typed in place of a passkey in this visit: no passkey was made, and none is spoken of. */
let keyUsed = false;

/**
 * WHICH OF THE TWO THIS VISIT ASKS FOR FIRST (way-asked.ts): the sender's word in the address (`other=1` the key,
 * `other=0` a passkey the person pressed for), and where nothing was said, what the record of this account's vault
 * says opened it last. Set as the page starts (`start`), before anything is asked.
 */
let asked: Asked = "passkey";
/** The record of the vault of the account this visit is about, as the page found it; none for an account being made. */
let kept: store.VaultRecord | undefined;

/** What a passkey, or the key typed in its place, gave: unlocked once. */
type Obtained = { unlock(): Promise<Unlocked> };

/** The link, under whatever the screen shows. Only on the vault's own page (never in a frame). */
const offerOther = (onPress: () => void) => {
    if (!here().own) return;
    const link = $<HTMLButtonElement>("other-way");
    link.textContent = KEY_WORDS.link;
    link.onclick = () => {
        link.onclick = null;
        onPress();
    };
    $("other").hidden = false;
};

/** The screen that asks for the key. Its 32 bytes, or nothing where the visitor goes back to the passkey. */
const askSecretKey = () =>
    new Promise<Uint8Array | undefined>((resolve, reject) => {
        // (Its title and its way back: "instead" only where a passkey was what this visit asked for first.)
        const words = keyScreenWords(asked === "key");
        screen(words.title, KEY_WORDS.lede(location.hostname));
        // (What the page's list says of a passkey is not said while the key is asked for, nor once it was used.)
        $("about-passkey").hidden = true;
        // (The account's name where it is known: the username a password manager keeps the key under.)
        const named = ACCOUNT_NAME.test(account) ? account : "";
        const form = secretKeyForm(
            here(),
            document,
            named,
            (secret) => {
                const field = form?.querySelector<HTMLInputElement>("#sk-field");
                if (field) submittedToPasswordManager(field);
                screen("One moment", "Making your keys.", true);
                resolve(secret);
            },
            () => {
                $("about-passkey").hidden = false;
                resolve(undefined);
            },
            words.back,
        );
        if (!form) return reject(new Error("A secret key is asked for on the vault's own page only."));
        $("sk").replaceChildren(form);
        $("sk").hidden = false;
        form.querySelector<HTMLInputElement>(named ? "#sk-field" : "#sk-name")?.focus();
    });

/**
 * A PASSKEY, OR THE KEY TYPED IN ITS PLACE (secret-key.ts `passkeyOrKey`). `draw` puts up the screen that says a
 * passkey is asked for; `request` asks for it. `userId`: the label a passkey made here would carry.
 */
const obtain = async (label: string, draw: () => void, request: (signal: AbortSignal) => Promise<PrfResult>, askFirst = false, userId?: Uint8Array): Promise<Obtained> => {
    const got = await passkeyOrKey({
        passkey: (signal, ask) => {
            draw();
            // (A request ended because the visitor left it is not a refusal of theirs, whatever the browser calls it:
            // `withGesture` would otherwise offer its button for it.)
            return withGesture(
                label,
                () =>
                    request(signal).catch((e) => {
                        throw signal.aborted ? new Error("left for another way") : e;
                    }),
                ask,
            );
        },
        offer: offerOther,
        withdraw: () => ($("other").hidden = true),
        key: askSecretKey,
        keyFirst: asked === "key" && here().own,
        askFirst,
        userId,
    });
    if (got.by === "key") keyUsed = true;
    return { unlock: () => unlockWith(got.prf) };
};

// ----------------------------------------------------------------- flows

/** "This browser already holds <account>": no passkey is made for a name whose vault or signing key is here and is an account's. */
const heldHere = async (): Promise<boolean> => {
    const record = await store.load(await idOf(account)).catch(() => undefined);
    if (record && !record.provisional) return true;
    return !record && (await keepsAccountKey(account, epochs()).catch(() => false));
};

const create = async () => {
    // (Only on the sign-in page's word for this very address: `start`.)
    const isNew = query.get("new") === "1";
    // A NEW ACCOUNT'S PASSKEY ONLY WHERE THIS NETWORK CAN CHECK ITS KEY AT ALL (signing.ts `noNewPasskey`): where it
    // cannot, no passkey and no vault is made, and the sign-in page says why, by the code. A check only.
    const stop = await noNewPasskey(isNew, askCheckers);
    if (stop) return leave(stop);
    // NOR FOR A NAME THAT IS ALREADY AN ACCOUNT'S (name-asked.ts): a passkey made for a name takes the place of the
    // one a passkey manager keeps for that name, so THE CHAIN IS ASKED BEFORE THE DEVICE IS. Only its plain "no such
    // account" goes on. "It is an account's", and an answer that is neither (a read that failed is never "no
    // account"), end the visit here: no passkey and no vault is made, and the visitor goes back with the failure mark,
    // why (`pk_cause`) and this page's words. A passkey to take an existing account over (no `new`) asks nothing.
    if (isNew) {
        screen("One moment", `Asking the network about ${account}.`, true);
        const name = await askName(account);
        if (name === "taken") return leave({ pk_error: "failed", pk_cause: "taken", pk_message: `${account} is already an account.` });
        if (name !== "free") return leave({ pk_error: "failed", pk_cause: "not-read", pk_message: `The network could not be asked about ${account}. No passkey was made.` });
    }
    // AND NONE FOR A NAME THIS BROWSER ALREADY HOLDS (`heldHere`: its vault or its signing key is here; the look a
    // sign-up with an invitation takes, `signUp`): a name that is held here is not a new account's. Looked at BEFORE
    // the device is asked: no passkey and no vault is made, and the visitor goes back with the failure mark and why
    // (`pk_cause`), no words of this page's.
    if (isNew && (await heldHere())) return leave({ pk_error: "failed", pk_cause: "held" });
    const creating = () => screen("Creating your passkey", "Follow the prompt from your device.", true);
    creating();
    $("who").textContent = `For ${account} on ${rootName}`;
    const chain = bytesToHex(await fetchChainId());
    // The passkey says which account it is for. One made to take an
    // account over never replaces a passkey that may still open it.
    const userId = userIdFor(account, chain, query.get("fresh") === "1");
    // (What the making of the vault below holds itself to, read BEFORE the device is asked: ops.ts `unlockBegins`.)
    const begun = await unlockBegins(account);
    const got = await obtain(
        "Create the passkey",
        creating,
        (signal) => createPasskey(rootName, { name: account, displayName: account }, () => screen("One more touch", "Confirm once more to finish setting up.", true), userId, signal),
        false,
        userId,
    );
    screen("One moment", "Making your keys.", true);
    const unlocked = await got.unlock();
    if (isNew) {
        // A NEW ACCOUNT'S PASSKEY PAGE HANDS NOTHING ON UNLESS ITS VAULT WAS MADE IN THIS VISIT. The vault is made with
        // the passkey, before the account itself, and carries the mark of a new account's making (store.ts
        // `VaultRecord.provisional`); what this page hands on is all that asking the network for the account needs. So a
        // making that fails is not passed over: it ends the visit as every failure of this page does (`fail`), and so
        // does one that answers anything but "created" (a vault of the name was here and was opened, not made).
        // Nothing is held then, and no handle goes back.
        //
        // A PASSKEY THAT MADE NO VAULT OPENS NOTHING: where the making fails, the password manager is told that the
        // passkey made here is of no use, where the browser has a way to (`dropPasskey`; a secret key typed in a
        // passkey's place made none). And a vault of the name that was found here all the same goes back as that
        // (`pk_cause`), with this page's words.
        //
        // THE NEW ACCOUNT'S TWO PUBLIC KEYS ARE KEPT WITH THE VAULT while it carries the mark (store.ts
        // `keepMadeKeys`), held to the count its making answered: a making that a lock in this storage overtook
        // ends here, and no handle goes back. Nothing reads the keys kept there; the two that go back are in this
        // page's word of what the passkey unlocked (`holdAndDescribe`).
        const vault: { madeAt?: number } = {};
        let found = false;
        try {
            // (The chain said, above, that the name is no account's: what a sign-up left here for it may go.)
            const made = await openVaultWith(unlocked, account, false, { ...begun, made: (locks) => void (vault.madeAt = locks) }, true, await mayStartAgain(true));
            found = made !== "created";
            if (found) throw new Error(`This browser already has a vault for ${account}.`);
            await store.keepMadeKeys(await idOf(account), vault.madeAt ?? 0, publicKeyBytes(unlocked, account, 0n, 0n));
        } catch (e) {
            if (!keyUsed) await dropPasskey(unlocked.credentialId);
            if (!found) throw e;
            return leave({ pk_error: "failed", pk_cause: "held", pk_message: (e as Error).message });
        }
    }
    const described = await holdAndDescribe(unlocked, { passwordUsed, made: isNew ? account : undefined });
    await leaveWith(described.handle);
};

/**
 * Whether a vault that a sign-up left here for this name may be started
 * again with the passkey just made. One that was given up may. But a
 * sign-up that goes into an app straight from this page (`signUp`) keeps
 * the account's signing key beside the vault as it was made, and marks the
 * vault the account's only once the account exists: it may not have come
 * that far. Such a vault is the account's own unless the chain says there
 * is no such account: only then does it go, and the key with it. Where the
 * chain cannot be asked it stays, and is opened as any vault is.
 *
 * `saidNone`: the chain was asked already whether the name is an account's
 * at all, and said it is none (`create`, which a new person reaches before
 * the node takes them for anybody, so the account's record is not theirs to
 * read): that answer stands and the record is not asked for.
 */
const mayStartAgain = async (saidNone = false): Promise<boolean> => {
    if (!(await keepsAccountKey(account, epochs()))) return true;
    const record = await store.load(await idOf(account));
    if (!record?.provisional) return true;
    const noSuchAccount =
        saidNone ||
        (await readRecord(account).then(
            (found) => found === undefined,
            () => false,
        ));
    if (noSuchAccount) await forgetAccountKey(account);
    return noSuchAccount;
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
    // (The list of the code that checks a key could not be had, the invite's page says. "Try again" only where it can help.)
    "network-cannot": () => "This network cannot create accounts from invitations yet.",
    "no-answer": () => "The network did not answer. Nothing was lost: try again.",
    // (The invite's page says the same: pressing again there is what works. The same name, the same invitation.)
    refused: () => "Go back and press Create passkey again.",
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
    screen(`Creating ${name}`, "Your keys are made. The network is creating the account.", true);
    $("said-by").textContent = `${host} says:`;
    $("said").textContent = said;
    $("said-box").hidden = !said;
    // (What is said there is said of a passkey. Its last line is set here: opened-with-words.ts `signUpWords`.)
    $("wait-after").textContent = signUpWords.onceIn;
    $("wait-passkey").hidden = keyUsed;
    $("wait").hidden = false;
};

/** Tells the password manager that a passkey made here opens nothing, where the browser has a way to. True if it was told. */
const dropPasskey = async (credentialId: string): Promise<boolean> => {
    if (!canDiscardPasskey()) return false;
    await discardPasskey(credentialId);
    return true;
};

/**
 * A sign-up: with an invite, as every sign-up is (invite.ts). `via`: the
 * window that opened this one, the invite's own page, which is asked where
 * the sign-up stands and told the keys.
 */
const signUp = async (via: Channel) => {
    // (The app, as the one place that reads it gives it: app.ts.)
    const app = appOnTheWay(query.get("app"));
    const path = query.get("path") ?? "/";
    if (!app || !path.startsWith("/") || path.startsWith("//")) return stuck("Nothing to do here", "This page is reached from signing up.");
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
    // (A name that is held here ends the round as every other refusal of it does, `endInvite`: the invitation's page
    // is told, and what can be done about the name is that page's to say. This window keeps no sentence of its own.)
    if (await heldHere()) return endInvite("held-here");
    const standing = await finaliseWith({});
    // (The invite's page says whether the invite is open and the name free; anything else is its to show.)
    if (standing.created || standing.code !== "not-confirmed") return endInvite(standing.created ? "refused" : standing.code);
    // AND THIS NETWORK MUST BE ABLE TO CHECK THE ACCOUNT'S KEY AT ALL (signing.ts `cannotSignHere`): where this host's
    // list of the code that checks a key cannot be read, or has no entry for the key's type, no passkey and no vault
    // is made, and the invite's page says why. A check only: nothing it read is kept, and each signing below reads
    // the list again by itself.
    // AND THE READER OF THE CHAIN'S HEAD MUST HAVE COME (signing.ts `headReader`): this road signs here (`askHead`
    // below), and the reader is a file of its own that is asked for at this check and waited for by it. Where it did
    // not come the round ends here too, as for a list that was not answered: never after a passkey was made.
    const cannot = await cannotSignHere(askCheckers, headReader);
    if (cannot) return endInvite(cannot);

    // The one-time key of the vault's frame under the app's page: where
    // that frame left it (it stays there until the account exists), or, in
    // a browser that kept no cookie for it, as the address carries it.
    const waited = await waitingOtk(app);
    const request = decodeRequest(waited.request ?? query.get("enter"));

    const creating = () => screen("Creating your passkey", "Follow the prompt from your device.", true);
    creating();
    const chain = bytesToHex(await fetchChainId());
    const userId = userIdFor(account, chain, false);
    // (What the making of the vault below holds itself to, read BEFORE the device is asked: ops.ts `unlockBegins`.)
    const begun = await unlockBegins(account);
    let got: Obtained;
    try {
        got = await obtain(
            "Create the passkey",
            creating,
            (signal) => createPasskey(rootName, { name: account, displayName: account }, () => screen("One more touch", "Confirm once more to finish setting up.", true), userId, signal),
            false,
            userId,
        );
    } catch (e) {
        if (e instanceof Cancelled) return backWith("cancelled");
        throw e;
    }
    screen("One moment", "Making your keys.", true);
    const unlocked = await got.unlock();
    let sealed: { message: string; key: string } | undefined;
    let login: string;
    const credentialId = unlocked.credentialId;
    // The passkey's GUEST key (what a sign-in page's passkey step logs in with: an identity of this passkey that names
    // no account). Kept until the account exists, to sign one guest login for the supervisor; wiped then.
    const guestKey = unlocked.guest.publicKey;
    const guestSecret = unlocked.guest.secret.slice();
    let keys: ReturnType<typeof publicKeys>;
    // (The count of the vault made below, as its making tells it: what this page's own later mark on that vault is
    // held to. store.ts `Begun.made`.)
    const vault: { madeAt?: number } = {};
    try {
        keys = publicKeys(unlocked, account, 0n, 0n);
        // The account's vault, made with its passkey before the account
        // itself, and its signing key beside it (as `create` does).
        const made = await openVaultWith(unlocked, account, false, { ...begun, made: (locks) => void (vault.madeAt = locks) }, true, await mayStartAgain());
        if (made !== "created") throw new Error(`This browser already has a vault for ${account}.`);
        // (Held to what was read before the device was asked, as the vault is.)
        await keepActiveKey(unlocked, account, 0n, 0n, begun);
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
            login = await signedLogin(account, app, keys.active.key, active, askHead, askCheckers);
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
        const again = asksAgain(code);
        if (!again) {
            // The passkey and the vault made for this name open nothing and never will: the password manager is
            // told to drop the passkey where the browser can tell it, and the visitor is told to where it cannot.
            await forgetAccountKey(account).catch(() => undefined);
            // (Where a secret key was typed there is no passkey to drop, and nothing is said of one.)
            const removed = !keyUsed && (await dropPasskey(credentialId));
            screen("The account was not created", keyUsed ? WORDS[code](account) : `${WORDS[code](account)} ${removed ? `Your password manager was told to remove the passkey made for ${account}.` : `The passkey made for ${account} opens nothing; you can delete it from your password manager.`}`);
            showWhy(code === "refused" ? outcome.detail : undefined);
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
            await forgetAccountKey(account).catch(() => undefined);
            if (!keyUsed) await dropPasskey(credentialId);
            return backWith(code);
        }
        outcome = await make();
    }

    // The account exists, with this passkey's keys: the vault is its own. WHO SAYS SO HERE IS THE INVITATION'S PAGE,
    // and no other window can: an answer is taken only from the window that opened this one, sent from the invitation
    // service's origin on this network, and only for a question this page put (invite.ts `openChannel`). The question
    // carried this visit's name and its two public keys; where its answer did not arrive, the one that follows asks
    // where the sign-up of that name stands (signup.ts `createAccount`). THE CHAIN IS NOT ASKED HERE: that the account
    // was made with those keys is the invitation page's word.
    // THE VAULT THIS VISIT MADE, which is what its count says: where the count moved since the making (the vault was
    // locked, or a later sign-up of the name made it anew while this page waited for the account), nothing is marked
    // here. A vault that is still this passkey's then becomes the account's own where the passkey is used for it and
    // the chain names its key (ops.ts `openOwnWith`).
    screen("One moment", `Taking you to ${app}.${rootName} as ${account}.`, true);
    if (vault.madeAt !== undefined)
        await store.confirm(await idOf(account), vault.madeAt).catch((e: unknown) => {
            if (!(e instanceof store.LockedMeanwhile)) throw e;
        });
    // What waits for the app's pages: the sealed keys with their sealed
    // one-time key, and the sign-in, if it is still good when it gets
    // there. Without either, the app's entering page takes the visitor
    // through signing in, which their new passkey does.
    await waited.clear();
    // (Making an account on the way into an app is the visitor's choice of it for that app: enter/chosen.ts.)
    await noteChosen(app, account).catch(() => undefined);
    const keysLeft = !sealed || (await putFor("keys", app, `${sealed.message}.${sealed.key}`));
    const fresh = Date.now() - signedAt < (LOGIN_SECONDS - 20) * 1000;
    const loginLeft = fresh && (await putFor("login", app, `${account}.${login}`));
    // THE INVITE'S PAGE IS TOLD, once, that this window's part is over (`done`): after the account exists it is asked
    // nothing, and it is told only when the keys and the sign-in are left for the app (or could not be).
    via.tell("done");
    // FOR THE SUPERVISOR: a guest login signed by the passkey's guest key, as its sign-in pages make one where the
    // passkey is used: public material and one signature, good for two minutes (the node takes none that ends
    // later). The supervisor's frame at the app exchanges it for the guest's session, which names no account: its
    // own requests and the network-wide visitor identity go under that, never under an account. With which
    // passkey made the account, for the supervisor's record of it: its id, AND WHICH KIND OF ID THAT IS, a passkey's
    // or what stands in for one where the secret key was typed here (own-login.ts: six words, the kind the last).
    try {
        const exp = Math.floor(Date.now() / 1000) + 110;
        const named: unknown = await fetch("/common/rootdomain", { cache: "no-store" }).then((r) => (r.ok ? r.json() : undefined));
        if (typeof named === "string" && named)
            await putOwnLogin(ownLoginText({ account, key: guestKey, exp, sig: signText(`psibase guest login\n${named}\n${exp}`, guestSecret), credentialId }, keyUsed ? "key" : "passkey"));
    } catch (e) {
        console.warn("The guest login was not left for the supervisor:", e);
    } finally {
        guestSecret.fill(0);
    }
    location.replace(appEntry(keysLeft && loginLeft));
};

const withExisting = async () => {
    // (No passkey is named to the device where the key is asked for, nor where this vault's record says the account's
    // secret key opens it: the id it is kept under only stands in for a passkey's. named-passkey.ts says the same of
    // the ids this page reads from the record itself.)
    const credential = asked === "key" || store.opensByKey(kept) ? null : query.get("credential");
    const got = await obtain(
        "Use your passkey",
        () => screen("Checking your passkey", "Follow the prompt from your device.", true),
        (signal) => readPasskey(credential ? fromB64Url(credential) : undefined, false, undefined, signal),
        query.get("ask") === "1",
    );
    screen("One moment", "Making your keys.", true);
    const described = await holdAndDescribe(await got.unlock(), { passwordUsed });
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
    const confirming = () => screen("Confirm with your passkey", `Showing the signing key of ${account}.`, true);
    confirming();
    const record = await store.load(await idOf(account));
    // (No passkey is named where the key is asked for, nor where the vault's record says key: named-passkey.ts.)
    const known = namedPasskey(record, asked);
    const unlocked = await (await obtain("Use your passkey", confirming, (signal) => readPasskey(known, false, undefined, signal))).unlock();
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
        `Anyone with this key can act as ${account}: send transactions and sign in. It cannot change the owner key or the recovery partner, and it stops working when you choose "Sign out other devices". This is signing key #${activeSeq}.`;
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
    // THE PROOF THAT THE PASSKEY WAS JUST USED IS THE VAULT'S OWN PAGE'S TO ASK FOR, AND IT ASKS BY ITS NOTE
    // (../go-mark.ts `takeAsked`): for this account, on the way back to that page's own address for the one thing the
    // visitor pressed for there, once. `fresh=1` in an address that has no such note behind it asks for nothing: the
    // vault is opened as by an address that does not say it, and no proof is left.
    const fresh = query.get("fresh") === "1" && takeAsked(window.sessionStorage, account, back?.href ?? "");
    const done = back?.href ?? `/?${new URLSearchParams({ account })}`;
    $("who").textContent = `${account} on ${rootName}`;
    const stop = async (title: string, detail: string, again: boolean, file = false, signIn = false) => {
        screen(title, detail);
        if (signIn) {
            // THE NODE REFUSED TO BE ASKED ABOUT THE ACCOUNT, NOT KNOWING THIS BROWSER (`signIn`: opened-with-words.ts
            // `ownUnlockSays`; and before anything was used, `attempt` below). The one way on is signing in (way-on.ts
            // `toSignIn`), and nothing is beside it: another try here would be refused the same.
            const on = toSignIn(account, rootHost(), location.protocol);
            await button(on.label);
            location.replace(on.href);
            return;
        }
        if (again) {
            // (The button names what the next try asks for first: opened-with-words.ts.)
            await button(unlockWords(asked === "key").again, back ? () => location.replace(back.href) : undefined);
            return attempt();
        }
        if (file) {
            // THE VAULT'S BACKUP FILE OPENS IT HERE (`file`: opened-with-words.ts `ownUnlockSays`). The one way on is
            // the vault's own page, where the file and its password are given; the way back stays beside it.
            const on = toVaultPage(unlockWords(false).openWithFile, account, back, location.origin);
            await button(on.label, back ? () => location.replace(back.href) : undefined);
            location.replace(on.href);
            return;
        }
        if (back) {
            await button("Back");
            location.replace(back.href);
        }
    };
    const attempt = async (): Promise<void> => {
        let unlocked: Unlocked | undefined;
        try {
            // (`opening`: the screen while a passkey is asked for. The page's first moment says what this visit asks
            // for first: where that is the key, nothing of a passkey. opened-with-words.ts.)
            const opening = () => screen("Opening your vault", unlockWords(false).opening(account), true);
            screen("Opening your vault", unlockWords(asked === "key").opening(account), true);
            // THE UNLOCK BEGINS HERE, BEFORE THE PASSKEY IS ASKED FOR (ops.ts `beginUnlock`): what is read now is
            // what the opening below holds itself to. The account signed out in another tab while the passkey sheet
            // is open, and the answer opens nothing: this page then says so, and the passkey is asked for again.
            const begun = await beginUnlock(account);
            const record = begun.record;
            // THE NODE IS ASKED ONCE BEFORE ANYTHING IS ASKED OF THE VISITOR, where this browser keeps no vault of the
            // account and holds nothing from its backup file (ops.ts `beginUnlock`, `refusedFirst`): a vault is then
            // made only by the chain's word, and where the node refuses the read, not knowing this browser, nothing
            // here mends that. The page says so at once, with the way to signing in, and asks for no passkey and no
            // key. NOTHING WAS USED YET, so the title names neither, the same whichever this visit asks for first
            // (opened-with-words.ts `ownUnlockNotAsked`). Whatever else the node answers decides nothing here: the
            // record is read again once what is used is in hand, and that read decides.
            if (await begun.refusedFirst(() => readRecord(account))) {
                const said = ownUnlockNotAsked(account, rootName);
                return await stop(said.title, said.detail, false, false, true);
            }
            // The passkeys this vault is wrapped for, where there is one.
            // (And none where the key is asked for, nor where the vault's record says key: named-passkey.ts.)
            const known = namedPasskey(record, asked);
            // If the passkey the vault was made with is not on this
            // device (the account's passkey was replaced since), the
            // visitor picks from what the device has, and is told below
            // what that passkey can and cannot do here.
            unlocked = await (
                await obtain("Use your passkey", opening, (signal) =>
                    readPasskey(known, false, undefined, signal).catch((e) => {
                        if (!known || !(e instanceof Cancelled)) throw e;
                        return readPasskey(undefined, false, undefined, signal);
                    }),
                )
            ).unlock();
            // THE VAULT'S OWN UNLOCK (ops.ts `openOwnWith`). Where what was used opens no wrapper of a vault that has
            // something to give it (the vault is open; or its secret is held from its backup file), the opening reads
            // the account's record from the chain to tell whose it is, and gives nothing to one that is not the
            // account's. At a vault that carries the mark of a new account's making it reads that record before it
            // opens anything. AND WHERE NO VAULT IS KEPT HERE (a new browser, or one being restored from its file) it
            // reads that record before it makes anything: a vault is made only with what makes the key the record
            // names, or from what is held from the vault's backup file. What is said where the vault was not opened
            // or made, and whether the vault's backup file is offered (only where the record has what a file is
            // checked against and the vault is locked at the look below): opened-with-words.ts `ownUnlockSays`.
            const opened = await begun.openOwn(unlocked, fresh, () => readRecord(account));
            // THE LOOK AFTER THE ANSWER, where the vault took nothing: whether it is open here now. The answer alone
            // does not say (another tab may open the vault after it), and a vault that is open is offered no file and
            // told nothing of an earlier passkey. (What is read to tell is wiped.)
            const still = opened.outcome === "wrong-passkey" ? await store.recall(await idOf(account)) : undefined;
            still?.fill(0);
            const said = ownUnlockSays(opened, keyUsed, account, store.hasCheck(record), still !== undefined, rootName);
            if (said) return await stop(said.title, said.detail, said.again, said.file, said.signIn);
            if (query.get("again") === "1" && back) {
                // Sent here because something on that page needed the
                // account's signature while its vault was locked. That was
                // not sent, and the page cannot carry it on by itself (it
                // is loaded anew): the visitor is told to do it again.
                screen("Your vault is unlocked", unlockWords(keyUsed).notSent(back.hostname));
                await button(`Back to ${back.hostname}`);
            }
            location.replace(done);
        } catch (e) {
            if (e instanceof Cancelled) return stop("Open your vault", unlockWords(asked === "key").opens(account), true);
            console.error(e);
            return stop(notOpenedTitle, e instanceof Error ? e.message : String(e), true);
        } finally {
            unlocked?.wipe();
        }
    };
    await attempt();
};

const start = async () => {
    // (The mark, and no key of an account that left since it was kept, BEFORE this page asks what is kept here: own-page.ts.)
    await ownPageStarts();
    $("host").textContent = location.hostname;
    $("brand-host").textContent = location.hostname;
    document.title = `Vault · ${rootName}`;
    const nothing = () => stuck("Nothing to do here", "This page is reached from signing in, from the vault or from an app.");
    // WHICH OF THE TWO IS ASKED FOR FIRST (way-asked.ts): the sender's word, and where it said nothing, what the record
    // of this account's vault says opened it last. A word that is none of the three is no address of ours. (A vault a
    // sign-up left here says nothing of the account that is being made now.)
    const vault = what !== "create" && what !== "invite" && ACCOUNT_NAME.test(account) ? await idOf(account) : undefined;
    kept = vault ? await store.load(vault) : undefined;
    // (No vault here yet, and one read from its backup file waits for this unlock: what the file says opened the vault
    // it was saved from stands in the record's place, for this one question. store.ts `markOf`.)
    const way = wayAsked(query.get("other"), vault ? await store.markOf(vault) : undefined);
    if (!way) return nothing();
    asked = way;
    if (!window.PublicKeyCredential || !navigator.credentials) {
        if (back && what !== "vault")
            return leave({ pk_error: "unsupported", pk_message: "Signing in here uses a passkey, and this browser doesn't offer them." });
        return screen("This browser has no passkeys", "Current versions of Safari, Chrome and Edge work, on a device with a screen lock.");
    }
    if (what === "vault") return ACCOUNT_NAME.test(account) ? openVault() : nothing();
    if (!back) return nothing();
    // A PASSKEY IS MADE, USED FOR ANOTHER PAGE, OR A KEY SHOWN ONLY ON THE WORD OF WHOEVER SENT THE VISITOR, AND ONLY
    // FOR THIS VERY ADDRESS (intent.ts): an address alone, which any page can send a visitor to, does none of it, and
    // neither does one that differs in any parameter from the one the note was made of. The note is taken first,
    // whatever comes of it. (A sign-up has its own word: the window that opened this one, the invite's page, `signUp`.)
    if (what !== null && NOTED.has(what) && !(await takeIntent(query)))
        return stuck("Nothing to do here", "This page is reached from signing in, when a passkey is to be made or used. Go back and try again.");
    try {
        if (what === "create" && ACCOUNT_NAME.test(account)) await create();
        else if (what === "invite" && ACCOUNT_NAME.test(account)) {
            if (!inviter) return stuck("Nothing to do here", "This page is reached from an invitation. Open your invitation's link and start there.");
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
