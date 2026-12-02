// Signing a terminal in. A terminal client (`clpsi`) that wants to act as an
// account shows a link to this page; the account's holder names the account
// here, approves with its passkey, and the account's SIGNING key (never its
// owner key) is handed to that terminal, sealed for it alone. The contract
// with the terminal, and what this does and does not defend against, is the
// section "Signing in to the terminal client through the browser" of
// doc/src/specifications/app-architecture/client-plugins.md.
//
// What this page holds to:
//
// - Nothing a person reads comes from the address. The link's fragment
//   supplies the terminal's one-time public key, its port and a nonce
//   (cli-login-link.ts), and that is all: the account is typed here.
// - The key is derived from the passkey, as "Export signing key" derives it
//   (manage.ts). The supervisor's key store is not read.
// - The one place the sealed record is sent is `http://127.0.0.1:<port>`,
//   built here from the port's number, by a form posted in a new tab: a
//   top-level navigation is the one request a public page may make to this
//   computer in every browser. This page never learns whether it arrived.
// - The same text can be pasted into the terminal instead. That is the one
//   way a stranger could be handed the key (he starts a sign-in on HIS
//   terminal and talks somebody into sending him the text), so it is
//   offered only after the delivery was tried, only for the code the
//   terminal shows, and behind a warning that says so.
// - Like every owner action, it asks for the account's own passkey, and
//   the passkey is the account's only if it derives the account's key on
//   the chain now.
import { looksLikeWif, wifDecode, wifEncode } from "@psibase/common-lib";

import { rootHost } from "../guest-session";
import { accountNumber, activeSecret, bytesToHex } from "./account-keys";
import {
    type TerminalLink,
    codeOf,
    deliveryUrl,
    parseLink,
    recordText,
    sameCode,
    sealRecord,
} from "./cli-login-link";
import { ANY_NAME_RULE } from "./context";
import {
    NETWORK_KEY,
    type Network,
    credentialFor,
    keysFor,
    loadDevice,
    noteTerminal,
    sameKey,
} from "./device";
import { guestLogin } from "./guest-login";
import {
    Cancelled,
    type Unlocked,
    accountOfUserId,
    fetchChainId,
    onPasskeyWithoutSecret,
    readPasskey,
    unlockWith,
} from "./passkey";

/**
 * How long a sealed record can still sign the terminal in, in seconds. The
 * terminal waits five minutes for one; a record that was made and not
 * delivered (a text copied and not pasted) is refused after this.
 */
const LIFETIME_S = 300;

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const root = rootHost();
const rootName = root.replace(/:\d+$/, "");
const siblingOrigin = (service: string) => `${window.location.protocol}//${service}.${root}`;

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
        a.className = "si-link";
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
// sign-in page made for them (fallback.ts). This page never makes a
// passkey, so it only ever asks for that password.

/** The account being asked about, for the password form's user name. */
let asking = "";
/** Whether this approval needed the passkey's password. */
let passwordWasUsed = false;

onPasskeyWithoutSecret(async (evidence) => {
    const { secretWithoutPrf } = await import("./fallback");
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
                lede.classList.remove("si-bad");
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
                        lede.classList.add("si-bad");
                        input.focus();
                        input.select();
                        return;
                    }
                    input.value = "";
                    working("Preparing the key", "Deriving it on this device.");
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
 * `Refused` with the reason, in words, when this browser cannot hand it
 * over, and leaves no key behind either way.
 */
const sealFor = async (link: TerminalLink, name: string): Promise<Approved> => {
    working("Checking this browser");
    // What this browser lists is about one chain: on another (the node was
    // started afresh under the same address), it lists nothing.
    const chain = bytesToHex(await fetchChainId());
    const listed =
        window.localStorage.getItem(NETWORK_KEY) === chain
            ? loadDevice().accounts.find((a) => a.name === name)
            : undefined;
    if (!listed) {
        throw new Refused(
            `This browser is not signed in to an account named ${name} on ${rootName}. Sign in to it in this browser first, then come back to this page.`,
            true,
        );
    }
    if (listed.source === "imported") {
        throw new Refused(
            `${name} is signed in here with a key from a key file, not with a passkey, and this page does not hand that key on. Give the terminal the key file itself.`,
        );
    }

    asking = name;
    passwordWasUsed = false;
    working(
        "Confirm with your passkey",
        `Handing the signing key of ${name} to a terminal on this computer.`,
    );
    let unlocked: Unlocked | undefined;
    let ownerSecret: Uint8Array | undefined;
    let active: Uint8Array | undefined;
    try {
        unlocked = await unlockWith(await readPasskey(credentialFor(name)));
        working("Preparing the key", "Deriving it on this device.");
        // The node wants to know who asks for an account's keys. A token
        // for this passkey, for this page only: the browser's own sign-in
        // is neither used nor changed.
        const unchecked = () => {
            throw new Refused(
                `Could not check ${name} with the network, so nothing was handed over. Try again.`,
            );
        };
        const session = await guestLogin(rootName, siblingOrigin("transact"), unlocked).catch(unchecked);
        const net: Network = { siblingOrigin, token: session.token };
        const found = await keysFor(net, unlocked, name).catch(unchecked);
        if (!found) {
            if (passwordWasUsed) {
                throw new Refused(
                    `That password does not open ${name} with this passkey. Check the entry for ${name} in your password manager.`,
                );
            }
            const labelled = accountOfUserId(unlocked.userId, chain);
            throw new Refused(
                labelled && labelled.here && labelled.account !== name
                    ? `That is the passkey for ${labelled.account}. Choose the one named ${name}.`
                    : `That passkey does not open ${name}.`,
            );
        }
        ownerSecret = found.keys.ownerSecret;
        if (!found.ownsIt) {
            throw new Refused(
                `This passkey does not hold the owner key of ${name}, so it cannot hand its signing key to a terminal.`,
            );
        }
        if (found.record.state !== "normal") {
            throw new Refused(
                `${name} is ${found.record.state}: nothing can be done as it for now, in a terminal or here.`,
            );
        }
        if (!sameKey(found.keys.active.key, found.record.active.key)) {
            throw new Refused(
                `The signing key ${name} has on the network is not one this passkey makes, so there is nothing here to hand over.`,
            );
        }
        // Derived from the owner secret, which is wiped as soon as the
        // record is made, as the signing key is once the record is sealed.
        active = activeSecret(
            unlocked.chainId,
            ownerSecret,
            accountNumber(name),
            found.record.active.seq,
        );
        const expires = Math.floor(Date.now() / 1000) + LIFETIME_S;
        const b = await sealRecord(
            link,
            recordText({
                chain: bytesToHex(unlocked.chainId),
                account: name,
                privateKey: wifEncode(active),
                expires,
            }),
        );
        // From here on a terminal may hold the key: said where the key is
        // replaced (manage.ts), whether or not it arrives.
        noteTerminal(name, found.keys.active.seq);
        return { account: name, b, expires };
    } finally {
        active?.fill(0);
        ownerSecret?.fill(0);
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
        const who = ANY_NAME_RULE.test(typed) ? typed : "this account";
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
        if (!ANY_NAME_RULE.test(typed)) {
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
                notice(err.message, { label: `Sign in to ${typed}`, href: "/sign-in.html" });
            } else {
                notice(
                    err instanceof Error && err.message
                        ? err.message
                        : "Something went wrong. Nothing was handed over.",
                );
            }
            return;
        } finally {
            busy = false;
        }
        window.setTimeout(expire, LIFETIME_S * 1000);
        // A browser opens a new tab only for a person's own press of a
        // button, and the one that started this may be too long ago by now
        // (a passkey prompt takes a while). Then one more press does it.
        const activation = (navigator as Navigator & { userActivation?: { isActive: boolean } })
            .userActivation;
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
    $("network").textContent = rootName;
    $<HTMLAnchorElement>("network").href = `${window.location.protocol}//${root}/`;
    $("start-network").textContent = rootName;

    // Inside another page nothing is shown and nothing is done: what is
    // typed and approved here must be seen whole, under this address.
    if (window.top !== window) {
        bad(
            "Open this page in a tab of its own",
            "Signing a terminal in is not done inside another page.",
        );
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
