// Signing a terminal in, on the vault's origin (gofractally/psibase#2334).
//
// A terminal client (`psicl`) that wants to act as an account shows a link
// to this page and a CODE; the account's holder names the account here,
// TYPES THE TERMINAL'S CODE, approves with its passkey, and the account's
// SIGNING key (never its owner key) is handed to that terminal, sealed for
// it alone; and with it THE ACCOUNT'S VAULT SECRET (terminal-secret.ts: the
// owner's ruling is that a terminal is trusted like a browser), so that its
// apps work there: what reads everything sealed to the account and opens its
// apps' data, which replacing the signing key does not take back. The
// terminal's vault keeps it in memory only. The contract with the
// terminal, and what this does and does not defend against, is the section
// "Signing in to the terminal client through the browser" of
// doc/src/specifications/app-architecture/client-plugins.md.
//
// It is here because the key is here: the vault keeps the account's signing
// key (keystore.ts), put there when the account was signed in on this
// browser, and no other origin can have it. What this page holds to:
//
// - THE APPROVAL IS BOUND TO THE TERMINAL THE PERSON IS LOOKING AT. The
//   link's fragment supplies the terminal's one-time public key, its port
//   and a nonce (cli-login-link.ts); the account is typed here; and before
//   the passkey is asked for, the person types the code that terminal
//   shows, which is made of that key and the account. A link that another
//   page, a message or another program made carries another key and has
//   another code: its page takes no code the person's terminal shows, and
//   hands nothing over. The code is typed, never shown here to be compared.
// - One thing a person reads comes from the address: the name the terminal
//   says its machine has, shown AS THE TERMINAL'S OWN WORD.
// - It does nothing inside another page, and nothing for a page that
//   opened it: the form is not there to press.
// - The key handed over is the one the CHAIN names for the account now.
//   The account's record (its state, its keys and their sequence numbers)
//   is read through the vault's own host (chain-record.ts: the vault's
//   pages reach no other), the passkey is asked for anew, and the account's
//   signing key is derived for the chain's present sequence numbers and
//   checked to be the chain's key. If the vault kept another key (the
//   account's signing key was replaced on another device) or none, it is
//   put right there and then, as when the account is signed in (`adopt`).
// - It refuses, in words: an account that is not in use (paused, frozen);
//   a passkey that does not hold the account's owner key; a passkey that
//   does not make the key the chain has. An unlocked vault is not enough:
//   the passkey is asked for every time.
// - Of this browser it requires what it can know without asking anyone: a
//   vault of the account here (an account signed in here from a key file
//   has none, and is not handed on).
// - The one place the sealed record is sent is `http://127.0.0.1:<port>`,
//   built here from the port's number, by a form posted in a new tab: a
//   top-level navigation is the one request a public page may make to this
//   computer in every browser. Nothing here fetches anything from it, and
//   this page never learns whether the record arrived.
// - The same text can be pasted into the terminal instead. That is the one
//   way a stranger could be handed the key (he starts a sign-in on HIS
//   terminal and talks somebody into typing HIS code and sending him the
//   text), so it is offered only after the delivery was tried, and behind
//   a warning that says what the text gives away.
// - AN ACCOUNT THAT IS OPENED WITH ITS SECRET KEY, typed in a passkey's place, has no passkey
//   (gofractally/psibase#3314): its approval asks for the key, on this page, and asks no device for anything.
//   Which of the two is asked first is what the record of the account's vault says (ways.ts), read as the name is
//   typed; the other is the small link under the button. What the terminal is handed is the same either way
//   (handed.ts), and what is refused above is refused of a typed key exactly as of a passkey. Where the key is
//   asked for, nothing says "passkey" (words.ts).
import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { accountNumber, bytesToHex, ownerSecret, publicKeyHex } from "../passkey/account-keys";
import { accountOfUserId } from "../passkey/labels";
import { namedPasskey } from "../passkey/named-passkey";
import { type UnlockBegun, activeKeyOf, adopt, unlockBegins } from "../passkey/ops";
import { Cancelled, type PrfResult, type Unlocked, fetchChainId, onPasskeyWithoutSecret, readPasskey, unlockWith } from "../passkey/passkey";
import { WORDS as KEY_WORDS, inPlaceOfPasskey, secretKeyForm } from "../passkey/secret-key";
import { ownPageStarts } from "../own-page";
import { here } from "../place";
import { idOf, rootHost } from "../session";
import * as store from "../store";

void store.markOwnPage();
import { type ChainRecord, NotSignedIn, readRecord, sameKey } from "./chain-record";
import { NotTheTerminalsCode, type TerminalLink, VERSION, deliveryUrl, isTheTerminalsCode, otherVersion, parseLink, sealForTerminal } from "./cli-login-link";
import { handedOver } from "./handed";
import { secretForTerminal } from "./terminal-secret";
import { type Pressed, type Way, offered, wayPressed } from "./ways";
import { terminalWords } from "./words";

/**
 * How long a sealed record can still sign the terminal in, in seconds. The
 * terminal waits five minutes for one; a record that was made and not
 * delivered (a text copied and not pasted) is refused after this.
 */
const LIFETIME_S = 300;

// An account's name as the chain has it: at most 24 characters (the
// vault's own name-to-number function refuses a longer one).
const ACCOUNT_NAME = accountNamePattern;

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

/** What is said when the code typed is not the code of the link's terminal for the account. */
const notTheCode = (who: string) =>
    `That is not the code of the terminal this link is from, for ${who}. Look at the terminal you started: it shows its code under the link, for the account you told it. If its code is a different one, this link was not made by your terminal: close this page. Nothing was handed over.`;

const root = rootHost();
const rootName = root.replace(/:\d+$/, "");

// ------------------------------------------------------------------ views

const VIEWS = ["bad", "start", "password", "key", "working", "send", "paste", "expired"] as const;
type View = (typeof VIEWS)[number];

const show = (view: View) => {
    for (const v of VIEWS) $(`view-${v}`).hidden = v !== view;
};

const working = (title: string, detail = "") => {
    $("working-title").textContent = title;
    $("working-detail").textContent = detail;
    show("working");
};

const bad = (title: string, text: string) => {
    $("bad-title").textContent = title;
    $("bad-text").textContent = text;
    show("bad");
};

/** Says why nothing was handed over, on the first screen, with at most one way on. */
const notice = (message?: string, link?: { label: string; href: string }) => {
    $("notice").textContent = message ?? "";
    $("notice").hidden = !message;
    const line = $("notice-link");
    line.textContent = "";
    line.hidden = !link;
    if (link) {
        const a = document.createElement("a");
        a.textContent = link.label;
        a.href = link.href;
        // In a tab of its own: this one keeps the terminal's link.
        a.target = "_blank";
        a.rel = "noopener";
        line.append(a);
    }
};

// ---------------------------------- a passkey that works with a password
//
// Some passkeys derive no secret and work together with a password the
// vault made for them (passkey/fallback.ts). This page never makes a
// passkey, so it only ever asks for that password.

/** The account being asked about, for the password form's user name. */
let asking = "";
/** Whether this approval asked for the passkey's password: so from where that screen is shown, until an approval next comes to ask for a passkey or a key (`sealFor`). */
let passwordWasUsed = false;

onPasskeyWithoutSecret(async (evidence) => {
    const { secretWithoutPrf, whyNotPassword } = await import("../passkey/fallback");
    const { gatedForm } = await import("../passkey/secret-key");
    return secretWithoutPrf(evidence, {
        keep: () => Promise.reject(new Error("This page does not make passkeys.")),
        ask: () =>
            new Promise<string>((resolve, reject) => {
                passwordWasUsed = true;
                const input = $<HTMLInputElement>("pw-input");
                $<HTMLInputElement>("pw-name").value = asking;
                input.value = "";
                $("pw-lede").textContent = `The passkey of ${asking} works together with a password that this site made when the passkey was created. Look in your password manager for the entry for ${window.location.hostname} under ${asking}.`;
                // The button is off, and why is said beside it, while the
                // field does not hold the password (secret-key.ts
                // `gatedForm`).
                gatedForm(
                    { form: $<HTMLFormElement>("pw-form"), field: input, go: $("pw-go"), why: $("pw-why") },
                    (text) => whyNotPassword(text, asking, asking),
                    (text) => {
                        input.value = "";
                        working("Preparing the key", "Sealing it on this device.");
                        resolve(text);
                    },
                );
                $("pw-cancel").onclick = () => reject(new Cancelled());
                show("password");
                input.focus();
            }),
    });
});

// --------------------------------------------------------- the approval

/** What was approved: the account, and its record sealed for the terminal. */
interface Approved {
    account: string;
    /** The sealed record, as it is posted or pasted. It opens only in that terminal. */
    b: string;
    /** Seconds since 1970, after which the terminal refuses it. */
    expires: number;
    /** It was approved with the account's secret key, typed: what follows says nothing of a passkey (words.ts). */
    byKey: boolean;
}

let approved: Approved | undefined;
let busy = false;

/** The person went back from the screen that asks for the key: no key was given and no device was asked. */
class WentBack extends Error {}

/**
 * THE SCREEN THAT ASKS FOR THE ACCOUNT'S SECRET KEY, in a passkey's place: what is being handed, and the key's form
 * (../passkey/secret-key.ts `secretKeyForm`: made on the vault's own page only; the account's name and its key as a
 * username and a password, the button off with the reason beside it while what is typed is no key). Its 32 bytes,
 * for `unlockWith`, which wipes them. The field is emptied here as they are given, as this page empties a passkey's
 * password: nothing is made on this page that a password manager has yet to save. `WentBack` where the person
 * leaves the screen.
 */
const typedKey = (name: string) =>
    new Promise<Uint8Array>((resolve, reject) => {
        const words = terminalWords(true);
        $("key-title").textContent = words.confirm;
        $("key-detail").textContent = words.handing(name);
        $("key-lede").textContent = KEY_WORDS.lede(window.location.hostname);
        const form = secretKeyForm(
            here(),
            document,
            // (The account named on the first screen: the username a password manager keeps the key under.)
            name,
            (secret) => {
                const field = form?.querySelector<HTMLInputElement>("#sk-field");
                if (field) field.value = "";
                working("Preparing the key", "Sealing it on this device.");
                resolve(secret);
            },
            () => reject(new WentBack()),
            // (The way back goes to the first screen, where the button and its link are: it asks for no passkey.)
            "Back",
        );
        if (!form) return reject(new Error("A secret key is asked for on the vault's own page only."));
        $("cl-sk").replaceChildren(form);
        show("key");
        form.querySelector<HTMLInputElement>("#sk-field")?.focus();
    });

/** Why nothing was handed over, in words; `signIn` when signing in to the account here is the way on. */
class Refused extends Error {
    constructor(
        message: string,
        readonly signIn = false,
    ) {
        super(message);
    }
}

/**
 * The account's signing key, sealed for the terminal of `link`. Throws
 * `Refused` with the reason, in words, when this vault cannot hand it
 * over, and leaves no key behind either way. `way`: what the approval is
 * given with, the account's passkey or its secret key typed here (ways.ts).
 */
const sealFor = async (link: TerminalLink, name: string, code: string, way: Way): Promise<Approved> => {
    working("Checking this vault");
    const chain = bytesToHex(await fetchChainId());
    // What this browser knows without asking anyone: whether it has a vault
    // of this account. An account that was signed in here with its passkey,
    // or with its secret key typed in a passkey's place, has one; an account
    // signed in from a key file (a signing key's PEM file) has not.
    const vault = await store.load(await idOf(name));
    if (!vault) {
        throw new Refused(
            `This vault keeps nothing for an account named ${name} on ${rootName}. Sign in to it in this browser first, then come back to this page. (An account that is signed in here from a key file is not handed on: give the terminal the key file itself.)`,
            true,
        );
    }
    // What the chain says of the account now, read through this host.
    let record: ChainRecord | undefined;
    try {
        record = await readRecord(name);
    } catch (e) {
        if (e instanceof NotSignedIn) {
            throw new Refused(
                `This browser is not signed in to ${rootName}, so ${name} cannot be checked with the network and nothing was handed over. Sign in to ${name} in this browser first, then come back to this page.`,
                true,
            );
        }
        throw new Refused(`Could not check ${name} with the network, so nothing was handed over. Try again.`);
    }
    if (!record) throw new Refused(`There is no account named ${name} on ${rootName}.`);
    if (record.state !== "normal") {
        throw new Refused(`${name} is ${record.state}: nothing can be done as it for now, in a terminal or here.`);
    }

    asking = name;
    passwordWasUsed = false;
    const byKey = way === "key";
    const words = terminalWords(byKey);
    // (The page's standing line, in the words of what this approval is given with.)
    $("cl-about").textContent = words.about;
    // (What the opening of the vault below holds itself to, read BEFORE the passkey or the key is asked for:
    // passkey/ops.ts `unlockBegins`. The account signed out in another tab meanwhile, and nothing is opened or kept.)
    const begun = await unlockBegins(name);
    let unlocked: Unlocked | undefined;
    try {
        // Anew, whether or not the vault is unlocked.
        let given: PrfResult;
        if (byKey) {
            // THE ACCOUNT'S SECRET KEY, typed here in a passkey's place: no device is asked for anything.
            given = inPlaceOfPasskey(await typedKey(name));
        } else {
            working(words.confirm, words.handing(name));
            // The passkey this vault was made with is asked for where there is one. (None is named where the vault's
            // record says the key opens it: the id it is kept under only stands in for a passkey's. named-passkey.ts.)
            given = await readPasskey(namedPasskey(vault, "passkey"));
        }
        unlocked = await unlockWith(given);
        working("Preparing the key", "Sealing it on this device.");
        // The account's keys under what was given, for the sequence numbers
        // the chain has now. It is the account's if it makes the account's
        // owner key; the key handed over is the chain's.
        const keys = await adopted(unlocked, name, record, byKey, begun);
        const expires = Math.floor(Date.now() / 1000) + LIFETIME_S;
        // The signing key, and the vault secret that what was given makes (it was just checked to be the
        // account's): what the terminal's vault is handed, the same on both ways (handed.ts).
        // (P is written out here and by no other caller: terminal-secret.ts.)
        const { publicKey, handOff } = handedOver(unlocked, name, { owner: record.owner.seq, active: record.active.seq }, chain, expires, secretForTerminal);
        if (!sameKey(publicKey, keys.active)) throw new Error("the key is not the one that was checked");
        let b: string;
        try {
            // Sealed for the terminal whose code was typed, and for no other (cli-login-link.ts).
            b = await sealForTerminal(link, code, handOff);
        } catch (e) {
            if (e instanceof NotTheTerminalsCode) throw new Refused(notTheCode(name));
            throw e;
        }
        // From here on a terminal may hold the key: noted, so that it is
        // said where the key is replaced, whether or not it arrives.
        await store.putRecord({
            id: store.terminalNoteId(chain, name),
            at: Math.floor(Date.now() / 1000),
            publicKey,
        } satisfies store.TerminalRecord);
        return { account: name, b, expires, byKey };
    } finally {
        unlocked?.wipe();
    }
};

/**
 * Tests the passkey against the account as the chain has it, and, if it is
 * the account's, makes the vault keep the account's PRESENT signing key (as
 * a log-in does: `adopt`). Gives the public key that was checked. Throws
 * `Refused` in words when the passkey is not the account's, or does not
 * make the key the chain has. `byKey`: what was given is the account's
 * secret key, typed, and the same tests are said of that (words.ts).
 * `begun`: what was read before either was asked for (`unlockBegins`).
 */
const adopted = async (unlocked: Unlocked, name: string, record: ChainRecord, byKey: boolean, begun: UnlockBegun): Promise<{ active: string }> => {
    const words = terminalWords(byKey);
    // Nothing is kept until both keys are known to be the chain's: the
    // public keys first (pk/account-keys does the same derivation).
    const owner = (() => {
        const secret = ownerSecret(unlocked.chainId, unlocked.root, accountNumber(name), record.owner.seq);
        try {
            return publicKeyHex(secret);
        } finally {
            secret.fill(0);
        }
    })();
    const active = (() => {
        const secret = activeKeyOf(unlocked, name, record.owner.seq, record.active.seq);
        try {
            return publicKeyHex(secret);
        } finally {
            secret.fill(0);
        }
    })();
    const ownsIt = sameKey(owner, record.owner.key);
    const signsForIt = sameKey(active, record.active.key);
    if (!ownsIt && !signsForIt) {
        if (passwordWasUsed) {
            throw new Refused(
                `That password does not open ${name} with this passkey. Check the entry for ${name} in your password manager.`,
            );
        }
        // (A passkey says whose it is; a typed key says nothing of that.)
        const labelled = byKey ? undefined : accountOfUserId(unlocked.userId, bytesToHex(unlocked.chainId));
        throw new Refused(
            labelled && labelled.here && labelled.account !== name
                ? `That is the passkey for ${labelled.account}. Choose the one named ${name}.`
                : words.notOpened(name),
        );
    }
    if (!ownsIt) throw new Refused(words.notOwner(name));
    if (!signsForIt) throw new Refused(words.notSigning(name));
    // The account's, and its present key: the vault keeps it from here on
    // (and no older one), whatever it kept before.
    // (FOUND TO BE THE ACCOUNT'S BY THE KEY, just above, against the record read from the chain: `adopt` is told so.)
    await adopt(unlocked, name, record.owner.seq, record.active.seq, begun, true);
    return { active };
};

// ------------------------------------------------------------ delivery

/**
 * Posts the sealed record to the terminal, in a new tab that the terminal
 * answers with a page of its own. The address is built here, from the
 * port's number; the new tab is given no handle on this page.
 */
const post = (link: TerminalLink, b: string) => {
    const form = document.createElement("form");
    form.method = "post";
    form.action = deliveryUrl(link);
    form.enctype = "application/x-www-form-urlencoded";
    form.target = "_blank";
    form.setAttribute("rel", "noopener");
    form.hidden = true;
    for (const [name, value] of [
        ["b", b],
        ["n", link.n],
    ]) {
        const field = document.createElement("input");
        field.type = "hidden";
        field.name = name;
        field.value = value;
        form.append(field);
    }
    document.body.append(form);
    form.submit();
    form.remove();
};

const showSend = (sent: boolean) => {
    const account = approved?.account ?? "";
    $("send-title").textContent = sent ? "Look at your terminal" : "Approved. One more step";
    $("send-text").textContent = sent
        ? `A new tab was opened to tell your terminal. If the terminal now says it is signed in as ${account}, you can close this page. It can then ${terminalWords(approved?.byKey === true).whatItGets(account)} ("Sign out other devices" in the account's settings replaces the signing key.)`
        : `Press the button to tell your terminal. A new tab opens and speaks to the terminal on this computer.`;
    $("cl-send").hidden = sent;
    $("send-again").hidden = !sent;
    $("paste-part").hidden = !sent;
    show("send");
};

const forget = () => {
    approved = undefined;
    $("cl-text").textContent = "";
};

const expire = () => {
    if (!approved) return;
    const account = approved.account;
    forget();
    $("expired-text").textContent =
        `The approval for ${account} was good for five minutes. If your terminal is signed in as ${account}, close this page. If it is not, start the sign-in again in the terminal: it shows a new link.`;
    show("expired");
};

// ------------------------------------------------------------- the page

const wire = (link: TerminalLink) => {
    const name = $<HTMLInputElement>("cl-name");
    /** What the record of the vault this browser has for `typed` says: the account's secret key opens it (../store.ts `opensByKey`). */
    const opensByKey = async (typed: string): Promise<boolean> => {
        if (!ACCOUNT_NAME.test(typed)) return false;
        try {
            return store.opensByKey(await store.load(await idOf(typed)));
        } catch {
            // Nothing could be read of it: asked as an account of which nothing is kept is.
            return false;
        }
    };
    /** Whether the first screen, as it is drawn, asks for the key first. */
    let keyFirst = false;
    /**
     * THE FIRST SCREEN'S WORDS FOR THE ACCOUNT NAMED, as its name is typed: what the terminal is given, the button and
     * the small link under it (ways.ts), the page's standing line; each by what opens that account's vault here.
     */
    const what = async () => {
        const typed = name.value.trim().toLowerCase();
        const byKey = await opensByKey(typed);
        // (The name was typed on while its vault was looked up: that name's answer draws the screen.)
        if (typed !== name.value.trim().toLowerCase()) return;
        keyFirst = byKey;
        const who = ACCOUNT_NAME.test(typed) ? typed : "this account";
        const words = terminalWords(byKey);
        $("cl-what").textContent = `The terminal whose code you type will be able to ${words.whatItGets(who)}`;
        $("cl-about").textContent = words.about;
        const { button, link: other } = offered(byKey);
        $("cl-approve").textContent = button;
        $("cl-other-way").textContent = other;
    };
    name.addEventListener("input", () => void what());
    void what();

    /** A press of the first screen's button, or of the small link under it. */
    const approve = async (pressed: Pressed) => {
        if (busy) return;
        notice();
        const typed = name.value.trim().toLowerCase();
        if (!ACCOUNT_NAME.test(typed)) {
            notice("Enter the name of the account the terminal should act as.");
            name.focus();
            return;
        }
        // THE TERMINAL'S CODE, before anything else is done and before the passkey or the key is asked for.
        const code = $<HTMLInputElement>("cl-code").value;
        // (AN APPROVAL IS UNDER WAY FROM HERE, before the first thing it waits for, which is the code's comparison: a
        // press that comes in that wait sets nothing off, as one that comes later. Until it ends, however it ends.)
        busy = true;
        try {
            if (!(await isTheTerminalsCode(link, typed, code))) {
                notice(code.trim() ? notTheCode(typed) : `Type the code your terminal shows for ${typed}. It shows it under the link, after you told it the account.`);
                $("cl-code").focus();
                return;
            }
            try {
                // (The screen as it stands for this very name, before anything is asked: what was pressed means what it says.)
                await what();
                approved = await sealFor(link, typed, code, wayPressed(keyFirst, pressed));
            } catch (err) {
                show("start");
                // (The first screen again, in the words of what opens this account's vault.)
                void what();
                if (err instanceof WentBack) {
                    // Nothing was asked of anybody, and nothing is said: the first screen is as it was.
                } else if (err instanceof Cancelled) {
                    // (Which of the two was left. The device's prompt: no passkey was used. Or the screen that asks
                    // for a passkey's password: the passkey was used, gave no secret, and no password was given for
                    // it. The note is of this approval alone: `sealFor` sets it back before it asks for a passkey or
                    // a key.)
                    notice(passwordWasUsed ? "No password was given for that passkey, so nothing was handed over." : "No passkey was used, so nothing was handed over.");
                } else if (err instanceof Refused && err.signIn) {
                    notice(err.message, {
                        label: `Sign in to ${typed}`,
                        href: `${window.location.protocol}//supervisor.${root}/sign-in.html`,
                    });
                } else {
                    notice(err instanceof Error && err.message ? err.message : "Something went wrong. Nothing was handed over.");
                }
                return;
            }
        } finally {
            busy = false;
        }
        window.setTimeout(expire, LIFETIME_S * 1000);
        // A browser opens a new tab only for a person's own press of a
        // button, and the one that started this may be too long ago by now
        // (a passkey prompt takes a while). Then one more press does it.
        const activation = (navigator as Navigator & { userActivation?: { isActive: boolean } }).userActivation;
        if (activation?.isActive) {
            post(link, approved.b);
            showSend(true);
        } else {
            showSend(false);
        }
    };
    $("start-form").addEventListener("submit", (e) => {
        e.preventDefault();
        void approve("button");
    });
    // THE OTHER OF THE TWO WAYS, from the small link under the button: the same name, the same code, the same tests.
    $("cl-other-way").addEventListener("click", () => void approve("link"));

    const send = () => {
        if (!approved) return;
        post(link, approved.b);
        showSend(true);
    };
    $("cl-send").addEventListener("click", send);
    $("cl-send-again").addEventListener("click", send);

    // The text to paste, for a terminal the new tab could not reach. (The
    // terminal's code was typed before the passkey was asked for.)
    $("cl-paste").addEventListener("click", () => {
        if (!approved) return;
        const account = approved.account;
        const warning = $("paste-warning");
        warning.textContent = "";
        const lead = document.createElement("strong");
        lead.textContent = terminalWords(approved.byKey).pasteLead(account);
        warning.append(
            lead,
            " Paste it only into the terminal that showed you the code. Anybody who asks you to send it to them is trying to take the account. If a website, a message or a person gave you the link or the code, stop: only a terminal you started yourself shows them.",
        );
        $("paste-label").textContent = `To see the text, type the account's name once more`;
        $<HTMLInputElement>("cl-confirm").value = "";
        $("paste-bad").hidden = true;
        $("paste-form").hidden = false;
        $("paste-shown").hidden = true;
        show("paste");
        $("cl-confirm").focus();
    });

    $("paste-form").addEventListener("submit", (e) => {
        e.preventDefault();
        if (!approved) return;
        const typed = $<HTMLInputElement>("cl-confirm").value.trim().toLowerCase();
        if (typed !== approved.account) {
            $("paste-bad").textContent = "That is not the account you approved.";
            $("paste-bad").hidden = false;
            return;
        }
        $("paste-bad").hidden = true;
        $("paste-form").hidden = true;
        $("cl-text").textContent = approved.b;
        const until = new Date(approved.expires * 1000).toLocaleTimeString(undefined, {
            hour: "2-digit",
            minute: "2-digit",
        });
        $("paste-hint").textContent =
            `The terminal takes it until ${until}, and only the terminal that made this link can open it. If you copy it, it stays on your clipboard until you copy something else. Once the terminal is signed in, close this page.`;
        $("paste-shown").hidden = false;
    });

    const copy = $<HTMLButtonElement>("cl-copy");
    copy.addEventListener("click", () => {
        if (!approved) return;
        void navigator.clipboard.writeText(approved.b).then(
            () => (copy.textContent = "Copied"),
            () => (copy.textContent = "Could not copy: select the text above"),
        );
    });
};

const start = async () => {
    // (No key of an account that left since it was kept, before this page reads what is kept here: own-page.ts.)
    await ownPageStarts();
    $("host").textContent = window.location.hostname;
    $("brand-host").textContent = window.location.hostname;
    document.title = `Vault · ${rootName}`;
    $("start-network").textContent = rootName;

    // Inside another page nothing is shown and nothing is done: what is
    // typed and approved here must be seen whole, under this address.
    if (window.top !== window) {
        bad("Open this page in a tab of its own", "Signing a terminal in is not done inside another page.");
        return;
    }
    // Nor for a page that opened this one and still holds it: a terminal's
    // link is opened by the person (or by the terminal, through the
    // system), never by a page. (A page can open this one without leaving
    // that trace; what stops it then is the terminal's code, which it does
    // not have for a key of its own.)
    if (window.opener) {
        bad(
            "Open the link from your terminal yourself",
            "Another page opened this one. Signing a terminal in starts from the link your terminal shows: copy it from the terminal into the address bar of a new tab. If you did not start a terminal, close this page.",
        );
        return;
    }
    const link = await parseLink(window.location.hash);
    if (!link) {
        const other = otherVersion(window.location.hash);
        if (other) {
            bad(
                "The terminal and this page are of different versions",
                `This link was made by a psicl that speaks version ${other} of the sign-in, and this page speaks version ${VERSION}. Update the older one (psicl, or the network's node). Nothing was handed over.`,
            );
        } else if (window.location.hash.length > 1) {
            bad(
                "This is not a terminal's link",
                "The link is incomplete or was changed on the way. Start the sign-in again in your terminal and open the link it shows. If the link came from anywhere else, close this page.",
            );
        } else {
            bad(
                "Nothing to sign in",
                "This page signs a terminal in, from the link the terminal shows. Start the sign-in in your terminal and open that link.",
            );
        }
        return;
    }
    if (!window.PublicKeyCredential || !navigator.credentials) {
        bad(
            "This browser cannot do this",
            "Signing a terminal in is approved with the account's passkey, and this browser doesn't offer passkeys.",
        );
        return;
    }
    // Another link in the same tab is another sign-in, from the start.
    window.addEventListener("hashchange", () => window.location.reload());
    // The sealed record does not outlive the page that made it: it goes
    // when the page is left, and a page the browser brings back from its
    // memory (Back, a tab reopened) starts again instead of showing what
    // it showed.
    window.addEventListener("pagehide", forget);
    window.addEventListener("pageshow", (e) => {
        if (e.persisted) window.location.reload();
    });
    // The one thing shown that came with the link, as what it is.
    $("cl-machine").textContent = `The terminal that made this link says its computer is named "${link.machine}". That is the terminal's own word: this page cannot check it.`;
    wire(link);
    // (The form can be pressed only from here: not inside another page, not for a page that opened this one. The
    // small link under its button is the other of the two ways, and is there only where the button can be pressed.)
    $<HTMLButtonElement>("cl-approve").disabled = false;
    $("cl-other").hidden = false;
    show("start");
    $("cl-name").focus();
};

void start();
