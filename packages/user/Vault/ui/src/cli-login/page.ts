// Signing a terminal in, on the vault's origin (gofractally/psibase#2334).
//
// A terminal client (`clpsi`) that wants to act as an account shows a link
// to this page; the account's holder names the account here, approves with
// its passkey, and the account's SIGNING key (never its owner key) is
// handed to that terminal, sealed for it alone. The contract with the
// terminal, and what this does and does not defend against, is the section
// "Signing in to the terminal client through the browser" of
// doc/src/specifications/app-architecture/client-plugins.md.
//
// It is here because the key is here: the vault keeps the account's signing
// key (keystore.ts), put there when the account was signed in on this
// browser, and no other origin can have it. What this page holds to:
//
// - Nothing a person reads comes from the address. The link's fragment
//   supplies the terminal's one-time public key, its port and a nonce
//   (cli-login-link.ts), and that is all: the account is typed here.
// - It says only what this browser knows: whether this vault keeps a
//   signing key for the account. It asks the network nothing (the vault's
//   pages reach no other host). Whether the key is still the account's on
//   the chain is the terminal's to check, and it does.
// - The passkey is asked for anew every time: an unlocked vault is not
//   enough to hand a key out of it. The passkey that opens the account's
//   vault is the one that counts.
// - The key is the one the vault keeps, as it keeps it; it is read for the
//   sealing and wiped. The sealed record is what leaves.
// - The one place the sealed record is sent is `http://127.0.0.1:<port>`,
//   built here from the port's number, by a form posted in a new tab: a
//   top-level navigation is the one request a public page may make to this
//   computer in every browser. Nothing here fetches anything from it, and
//   this page never learns whether the record arrived.
// - The same text can be pasted into the terminal instead. That is the one
//   way a stranger could be handed the key (he starts a sign-in on HIS
//   terminal and talks somebody into sending him the text), so it is
//   offered only after the delivery was tried, only for the code the
//   terminal shows, and behind a warning that says so.
import { accountSecret, holdsAccountKey } from "../keystore";
import { bytesToHex, publicKeyHex } from "../passkey/account-keys";
import { looksLikeWif, wifDecode, wifEncode } from "../passkey/common-lib";
import { accountOfUserId } from "../passkey/labels";
import { openVaultWith } from "../passkey/ops";
import { Cancelled, type Unlocked, fetchChainId, onPasskeyWithoutSecret, readPasskey, unlockWith } from "../passkey/passkey";
import { idOf, rootHost } from "../session";
import * as store from "../store";
import { type TerminalLink, codeOf, deliveryUrl, parseLink, recordText, sameCode, sealRecord } from "./cli-login-link";

/**
 * How long a sealed record can still sign the terminal in, in seconds. The
 * terminal waits five minutes for one; a record that was made and not
 * delivered (a text copied and not pasted) is refused after this.
 */
const LIFETIME_S = 300;

// An account's name as the chain has it: at most ten characters (the
// vault's own name-to-number function refuses a longer one).
const ACCOUNT_NAME = /^[a-z][a-z0-9-]{0,9}$/;

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const root = rootHost();
const rootName = root.replace(/:\d+$/, "");

// ------------------------------------------------------------------ views

const VIEWS = ["bad", "start", "password", "working", "send", "paste", "expired"] as const;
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
/** Whether this approval needed the passkey's password. */
let passwordWasUsed = false;

onPasskeyWithoutSecret(async (evidence) => {
    const { secretWithoutPrf } = await import("../passkey/fallback");
    return secretWithoutPrf(evidence, {
        keep: () => Promise.reject(new Error("This page does not make passkeys.")),
        ask: () =>
            new Promise<string>((resolve, reject) => {
                passwordWasUsed = true;
                const form = $<HTMLFormElement>("pw-form");
                const input = $<HTMLInputElement>("pw-input");
                const lede = $("pw-lede");
                $<HTMLInputElement>("pw-name").value = asking;
                input.value = "";
                lede.textContent = `The passkey of ${asking} works together with a password that this site made when the passkey was created. Look in your password manager for the entry for ${window.location.hostname} under ${asking}. It is 52 characters and starts with K or L.`;
                lede.classList.remove("notice");
                form.onsubmit = (e) => {
                    e.preventDefault();
                    const text = input.value;
                    let wellFormed = looksLikeWif(text.trim());
                    try {
                        if (wellFormed) wifDecode(text.trim());
                    } catch {
                        wellFormed = false;
                    }
                    if (!wellFormed) {
                        lede.textContent = `That is not the password this site made for ${asking}. It is 52 characters and starts with K or L. Check the entry for ${asking} in your password manager.`;
                        lede.classList.add("notice");
                        input.focus();
                        input.select();
                        return;
                    }
                    input.value = "";
                    working("Preparing the key", "Sealing it on this device.");
                    resolve(text);
                };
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
}

let approved: Approved | undefined;
let busy = false;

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
 * over, and leaves no key behind either way.
 */
const sealFor = async (link: TerminalLink, name: string): Promise<Approved> => {
    working("Checking this vault");
    const chain = bytesToHex(await fetchChainId());
    // What this browser knows: whether a vault of this account, on this
    // chain, keeps a signing key for it. An account that was signed in here
    // with its passkey has one; an account signed in from a key file has
    // not (its key is kept as one that was handed in, under no account).
    const record = await store.load(await idOf(name));
    if (!record || !(await holdsAccountKey(name))) {
        throw new Refused(
            `This vault keeps no signing key for an account named ${name} on ${rootName}. Sign in to it in this browser with its passkey first, then come back to this page. (An account that is signed in here from a key file is not handed on: give the terminal the key file itself.)`,
            true,
        );
    }

    asking = name;
    passwordWasUsed = false;
    working("Confirm with your passkey", `Handing the signing key of ${name} to a terminal on this computer.`);
    let unlocked: Unlocked | undefined;
    let secret: Uint8Array | undefined;
    try {
        // Anew, whether or not the vault is unlocked. The passkey this
        // vault was made with is asked for where there is one.
        const known = record.wrappers.length === 1 ? record.wrappers[0].credentialId : undefined;
        unlocked = await unlockWith(await readPasskey(known));
        working("Preparing the key", "Sealing it on this device.");
        try {
            await openVaultWith(unlocked, name, false);
        } catch (e) {
            if (!(e instanceof Error && e.message === "wrong-passkey")) throw e;
            if (passwordWasUsed) {
                throw new Refused(
                    `That password does not open ${name}'s vault with this passkey. Check the entry for ${name} in your password manager.`,
                );
            }
            const labelled = accountOfUserId(unlocked.userId, chain);
            throw new Refused(
                labelled && labelled.here && labelled.account !== name
                    ? `That is the passkey for ${labelled.account}. Choose the one named ${name}.`
                    : `That passkey does not open ${name}'s vault.`,
            );
        }
        const kept = await accountSecret(name);
        if (!kept) throw new Refused(`The signing key of ${name} could not be read from this vault, so nothing was handed over. Try again.`);
        secret = kept.secret;
        if (kept.curve !== "k1") {
            throw new Refused(`The signing key this vault keeps for ${name} is not of the kind a terminal is handed.`);
        }
        const publicKey = publicKeyHex(secret);
        const expires = Math.floor(Date.now() / 1000) + LIFETIME_S;
        const b = await sealRecord(
            link,
            recordText({
                chain,
                account: name,
                privateKey: wifEncode(secret),
                expires,
            }),
        );
        // From here on a terminal may hold the key: noted, so that it is
        // said where the key is replaced, whether or not it arrives.
        await store.putRecord({
            id: store.terminalNoteId(chain, name),
            at: Math.floor(Date.now() / 1000),
            publicKey,
        } satisfies store.TerminalRecord);
        return { account: name, b, expires };
    } finally {
        secret?.fill(0);
        unlocked?.wipe();
    }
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
        ? `A new tab was opened to tell your terminal. If the terminal now says it is signed in as ${account}, you can close this page. It can then act as ${account} until you replace the account's signing key ("Sign out other devices" in the account's settings).`
        : `Press the button to tell your terminal. A new tab opens and speaks to the terminal on this computer.`;
    $("cl-send").hidden = sent;
    $("send-again").hidden = !sent;
    $("code-part").hidden = !sent;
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
    const what = () => {
        const typed = name.value.trim().toLowerCase();
        const who = ACCOUNT_NAME.test(typed) ? typed : "this account";
        $("cl-what").textContent =
            `A program on this computer will be able to act as ${who} until you replace the account's signing key.`;
    };
    name.addEventListener("input", what);
    what();

    $("start-form").addEventListener("submit", async (e) => {
        e.preventDefault();
        if (busy) return;
        notice();
        const typed = name.value.trim().toLowerCase();
        if (!ACCOUNT_NAME.test(typed)) {
            notice("Enter the name of the account the terminal should act as.");
            name.focus();
            return;
        }
        busy = true;
        try {
            approved = await sealFor(link, typed);
        } catch (err) {
            show("start");
            if (err instanceof Cancelled) {
                notice("No passkey was used, so nothing was handed over.");
            } else if (err instanceof Refused && err.signIn) {
                notice(err.message, {
                    label: `Sign in to ${typed}`,
                    href: `${window.location.protocol}//supervisor.${root}/sign-in.html`,
                });
            } else {
                notice(err instanceof Error && err.message ? err.message : "Something went wrong. Nothing was handed over.");
            }
            return;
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
    });

    const send = () => {
        if (!approved) return;
        post(link, approved.b);
        showSend(true);
    };
    $("cl-send").addEventListener("click", send);
    $("cl-send-again").addEventListener("click", send);

    // The text to paste, for a terminal the new tab could not reach. Only
    // for the code that terminal shows: a checksum of this page's own link,
    // so a slip of the fingers and a link that was changed on the way both
    // end here.
    $("code-form").addEventListener("submit", async (e) => {
        e.preventDefault();
        if (!approved) return;
        const said = $("code-notice");
        if (!sameCode($<HTMLInputElement>("cl-code").value, await codeOf(link))) {
            said.textContent =
                "That is not the code of this link. Compare it with the one your terminal shows. If it still differs, this is not the link your terminal made: close this page and start again in the terminal.";
            said.hidden = false;
            return;
        }
        said.hidden = true;
        const account = approved.account;
        const warning = $("paste-warning");
        warning.textContent = "";
        const lead = document.createElement("strong");
        lead.textContent = `This text lets whoever has it act as ${account} until its key is replaced.`;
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
    const link = await parseLink(window.location.hash);
    if (!link) {
        if (window.location.hash.length > 1) {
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
    wire(link);
    show("start");
    $("cl-name").focus();
};

void start();
