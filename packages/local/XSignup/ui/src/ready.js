// THE INVITATION (gofractally/psibase#2532): the provider has answered, and
// the visitor is given what every new account enters by, an invite. Reached
// as `/ready?ticket=<ticket>`.
//
// It asks this host:
//
//   POST /ticket/info {ticket}                  where this sign-up stands:
//                                               { state: "verified" | "started",
//                                                 handle, provider }
//   POST /invite {ticket, fingerprint, sealed}  the node makes the invite, as
//                                               its inviting account, and
//                                               answers { id, address }
//
// THE LINK'S SECRET IS MADE HERE AND NEVER SENT. This page makes the
// invite's signing key and a secret, seals the key under the secret, and
// tells the service the key's fingerprint and the sealed key: what the chain
// keeps beside every invite (packages/user/Invite/ui/src/link.ts). The
// secret goes only into the fragment of the address this page then goes to,
// `invite.<network>/i/<address>#<secret>`, which a browser sends to no
// server. The node cannot use the invite it paid for; whoever has this
// browser's address bar can.
//
// The key and the secret are kept for this tab (sessionStorage, by ticket)
// until the visitor has gone: a reload asks for the same invite again, and
// makes no second one.
import { $, TICKET, api, inviteErrorWords, notice, providerErrorWords, root, rootName } from "./common.js";

const query = new URLSearchParams(location.search);
const ticket = query.get("ticket");

const b64url = (bytes) =>
    btoa(String.fromCharCode(...bytes))
        .replace(/\+/g, "-")
        .replace(/\//g, "_")
        .replace(/=+$/, "");
const toHex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

const P256 = { name: "ECDSA", namedCurve: "P-256" };

/** A new invite's key, sealed with a new secret: as the invite app makes one (link.ts `make`). */
const make = async () => {
    const pair = await crypto.subtle.generateKey(P256, true, ["sign", "verify"]);
    const spki = new Uint8Array(await crypto.subtle.exportKey("spki", pair.publicKey));
    const pkcs8 = new Uint8Array(await crypto.subtle.exportKey("pkcs8", pair.privateKey));
    const secret = crypto.getRandomValues(new Uint8Array(16));
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const key = await crypto.subtle.importKey("raw", secret, "AES-GCM", false, ["encrypt"]);
    const sealed = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, pkcs8));
    pkcs8.fill(0);
    const whole = new Uint8Array(iv.length + sealed.length);
    whole.set(iv);
    whole.set(sealed, iv.length);
    return {
        fingerprint: toHex(new Uint8Array(await crypto.subtle.digest("SHA-256", spki))),
        sealed: b64url(whole),
        secret: b64url(secret),
    };
};

const KEPT = `invite:${ticket}`;
/** This tab's key for this ticket: the one made before, or a new one. */
const keyOfTab = async () => {
    try {
        const kept = JSON.parse(sessionStorage.getItem(KEPT) ?? "null");
        if (kept && typeof kept.fingerprint === "string" && typeof kept.sealed === "string" && typeof kept.secret === "string") return kept;
    } catch {
        // Not kept, or not readable: a new one.
    }
    const made = await make();
    try {
        sessionStorage.setItem(KEPT, JSON.stringify(made));
    } catch {
        // A browser that keeps nothing: a reload makes another invite.
    }
    return made;
};

const over = (text, startAgain = true) => {
    $("lede").textContent = text;
    $("leave").hidden = !startAgain;
};

const ask = async () => {
    $("again").hidden = true;
    notice();
    const key = await keyOfTab();
    let made;
    try {
        made = await api("/invite", { ticket, fingerprint: key.fingerprint, sealed: key.sealed });
    } catch (e) {
        notice(inviteErrorWords(e.code, e.message, rootName));
        // Asking again is of use where the network did not confirm in time or could not be reached; not where it refused.
        const again = e.code === "not-confirmed" || e.status === undefined || e.status >= 500;
        $("again").hidden = !again || e.code === "closed";
        $("leave").hidden = false;
        $("lede").textContent = "";
        return;
    }
    if (typeof made.address !== "string" || !/^[0-9a-z]{1,7}$/.test(made.address)) {
        notice("Something went wrong. Try again.");
        $("again").hidden = false;
        return;
    }
    $("lede").textContent = "Your invitation is ready.";
    // (In place of this page: Back from the invitation is not to ask for a second one.)
    location.replace(`${location.protocol}//invite.${root}/i/${made.address}#${key.secret}`);
};

const start = async () => {
    $("host").textContent = `${location.hostname} · the sign-up service of ${rootName}`;
    $("again").addEventListener("click", () => void ask());
    if (!ticket || !TICKET.test(ticket)) return over("This page is reached from creating an account.", false);
    let info;
    try {
        info = await api("/ticket/info", { ticket });
    } catch (e) {
        // (A ticket counts only in the browser it was issued to.)
        return over(e.code === "other-browser" ? providerErrorWords("other-browser") : e.status === 404 || e.status === 410 ? "This sign-up ran out of time. Start again." : e.message);
    }
    if (info.state !== "verified") return location.replace("/");
    const from = typeof info.provider === "string" && info.provider ? ` on ${info.provider}` : "";
    $("lede").textContent = `You're verified as ${typeof info.handle === "string" && info.handle ? info.handle : "a person"}${from}. Making your invitation to ${rootName}…`;
    await ask();
};

void start();
