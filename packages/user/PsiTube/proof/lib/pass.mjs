// THE SWARM PASS: the host's signed word that one account may join the
// swarm of one video for a short time. The tracker admits a socket on a
// pass and on nothing else, and takes each pass once.
// STAND-INS in the proof: the body is JSON (the design: pssz) and the key
// is a P-256 key made at start (the design: the host's key on chain).
const b64 = (bytes) => btoa(String.fromCharCode(...new Uint8Array(bytes))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
const unb64 = (text) => Uint8Array.from(atob(text.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
const ALG = { name: "ECDSA", namedCurve: "P-256" };
const SIGN = { name: "ECDSA", hash: "SHA-256" };
const CONTEXT = "psitube/swarm-pass/v1\n";

/** The longest a pass may live. */
export const PASS_LIFE_MS = 30000;

export const hostKeys = () => crypto.subtle.generateKey(ALG, true, ["sign", "verify"]);

/** `{ id, manifest, account, charged, expires_ms }` signed by the host. */
export const signPass = async (privateKey, body) => {
    const text = JSON.stringify([body.id, body.manifest, body.account, body.charged, body.expires_ms]);
    const signature = await crypto.subtle.sign(SIGN, privateKey, new TextEncoder().encode(CONTEXT + text));
    return `${b64(new TextEncoder().encode(text))}.${b64(signature)}`;
};

/** The body of a pass that the host signed and that has not ended; else null. */
export const openPass = async (publicKey, pass, now_ms) => {
    try {
        if (typeof pass !== "string" || pass.length > 1024) return null;
        const [body, signature, more] = pass.split(".");
        if (!body || !signature || more !== undefined) return null;
        const text = new TextDecoder().decode(unb64(body));
        if (!(await crypto.subtle.verify(SIGN, publicKey, unb64(signature), new TextEncoder().encode(CONTEXT + text)))) return null;
        const [id, manifest, account, charged, expires_ms] = JSON.parse(text);
        if (typeof id !== "string" || typeof manifest !== "string" || typeof account !== "string" || account === "" || typeof charged !== "string" || charged === "") return null;
        if (!Number.isInteger(expires_ms) || expires_ms <= now_ms || expires_ms > now_ms + PASS_LIFE_MS) return null;
        return { id, manifest, account, charged, expires_ms };
    } catch {
        return null;
    }
};
