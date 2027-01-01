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
import { $, api, hostLine, inviteErrorWords, notice, root, rootName, showUnsupported, supportsAccount, TICKET } from "./common.js";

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

/** This tab's key for this ticket: the one made before, or a new one. */
const keyOfTab = async (ticket) => {
    const keptAt = `invite:${ticket}`;
    try {
        const kept = JSON.parse(sessionStorage.getItem(keptAt) ?? "null");
        if (kept && typeof kept.fingerprint === "string" && typeof kept.sealed === "string" && typeof kept.secret === "string") return kept;
    } catch {
        // Not kept, or not readable: a new one.
    }
    const made = await make();
    try {
        sessionStorage.setItem(keptAt, JSON.stringify(made));
    } catch {
        // A browser that keeps nothing: a reload makes another invite.
    }
    return made;
};

export const finishSignup = async (ticket) => {
    if (!supportsAccount()) return showUnsupported();
    if (typeof ticket !== "string" || !TICKET.test(ticket)) {
        $("signup").hidden = false;
        $("lede").textContent = "This page is reached from creating an account.";
        $("leave").hidden = false;
        return;
    }

    let key;
    const attempt = async () => {
        $("again").hidden = true;
        if ($("providers")?.hidden || !$("providers")) $("signup").hidden = true;
        notice();
        $("signup").setAttribute("aria-busy", "true");
        try {
            const info = await api("/ticket/info", { ticket });
            if (info?.state !== "verified") return location.replace("/");
            key ??= await keyOfTab(ticket);
            const made = await api("/invite", { ticket, fingerprint: key.fingerprint, sealed: key.sealed });
            if (typeof made?.address !== "string" || !/^[0-9a-z]{1,7}$/.test(made.address)) throw new Error();
            location.replace(`${location.protocol}//invite.${root}/i/${made.address}#${key.secret}`);
        } catch (e) {
            $("signup").removeAttribute("aria-busy");
            $("signup").hidden = false;
            if ($("providers")) $("providers").hidden = true;
            $("leave").textContent = "Start again";
            $("leave").href = "/";
            $("leave").hidden = false;
            const expired = e.status === 404 || e.status === 410;
            notice(inviteErrorWords(expired ? "ticket-expired" : e.code, e.message, rootName));
            const retryable = e.code === "not-confirmed" || e.status === undefined || e.status >= 500;
            $("again").hidden = !retryable || e.code === "closed";
        }
    };
    $("again").onclick = attempt;
    await attempt();
};

if (globalThis.location?.pathname === "/ready") {
    $("host").textContent = hostLine(rootName);
    void finishSignup(new URLSearchParams(location.search).get("ticket"));
}
