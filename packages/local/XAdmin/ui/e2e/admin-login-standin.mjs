// A STAND-IN FOR THE NODE'S `/admin-login/*` ROUTES (gofractally/psibase#2395).
//
// IT IS NOT THE NODE'S CODE AND PROVES NOTHING ABOUT THE NODE. It was written
// from the routes' description (the "first slice" contract: JSON in and out,
// binary fields base64url without padding) before the node had them, so that
// the admin UI's client code and screens could be tested: by the unit test
// (test/admin-login.test.mjs, through a `fetch` of its own) and by the browser
// test (e2e/admin-login.mjs, through Playwright's `route`).
//
// It keeps the state the description names: armed > enrolled > signed in >
// out. And it checks what a node would have to: the caller's Origin on every
// POST, the one-time password (five wrong tries disarm), that a challenge is
// one it gave and is used once, the browser's client data (type, challenge,
// origin), the relying party in the authenticator data, user verification,
// ES256 only, and at sign-in the signature, with the public key that was
// enrolled.
import crypto from "node:crypto";

const B64URL = /^[A-Za-z0-9_-]+$/;
const b64 = (bytes) => Buffer.from(bytes).toString("base64url");
const bytesOf = (text) => Buffer.from(text, "base64url");
const sha256 = (bytes) => crypto.createHash("sha256").update(bytes).digest();

const COOKIE = "__Host-ADMIN";

/**
 * `host`: the admin host with its port (`x-admin.<root>:<port>`); `rootHost`:
 * the network's root host; `password`: the one-time password the "node was
 * started with" (none, or under 16 characters: enrolment is not armed).
 */
export const adminLoginStandIn = ({ host, rootHost, password }) => {
    const origin = `https://${host}`;
    const rpId = host.replace(/:\d+$/, "");
    const s = {
        password: typeof password === "string" && password.length >= 16 ? password : undefined,
        wrong: 0,
        /** The enrolled passkey: `{ id, publicKey }` (base64url; DER SPKI). */
        passkey: undefined,
        /** Challenges given and not used: challenge > "enroll" | "sign-in". */
        challenges: new Map(),
        /** The sessions' cookie values. */
        sessions: new Set(),
        /** The admin tokens given and not ended: token > the session it was given to ("" for an admin by other means). */
        tokens: new Map(),
        /** The request is an admin's by other means (loopback, an appointed account). */
        authorizedOtherwise: false,
    };
    const armed = () => !!s.password && !s.passkey && s.wrong < 5;
    const json = (status, body, cookie) => ({ status, body: JSON.stringify(body), contentType: "application/json", ...(cookie !== undefined ? { cookie } : {}) });
    const refuse = (status, error) => json(status, { error });
    const sessionOf = (headers) =>
        (headers.cookie ?? "")
            .split(";")
            .map((c) => c.trim().split("="))
            .filter(([name, value]) => name === COOKIE && s.sessions.has(value))
            .map(([, value]) => value)[0];
    const challenge = (kind) => {
        const made = b64(crypto.randomBytes(32));
        s.challenges.set(made, kind);
        return made;
    };
    const signIn = () => {
        const value = b64(crypto.randomBytes(24));
        s.sessions.add(value);
        return json(200, { signedIn: true }, `${COOKIE}=${value}; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age=43200`);
    };
    /** The fields named, each a non-empty base64url string. */
    const fields = (body, names) => names.find((name) => typeof body[name] !== "string" || !B64URL.test(body[name]));
    /** The browser's client data and the authenticator's, checked as a relying party checks them. Says what is wrong, or nothing. */
    const checked = (body, type, kind) => {
        if (s.challenges.get(body.challenge) !== kind) return "the challenge is not one this node gave, or was used";
        s.challenges.delete(body.challenge);
        let client;
        try {
            client = JSON.parse(bytesOf(body.clientDataJSON).toString("utf8"));
        } catch {
            return "clientDataJSON is not JSON";
        }
        if (client.type !== type) return `clientDataJSON is of type ${client.type}`;
        if (client.challenge !== body.challenge) return "clientDataJSON has another challenge";
        if (client.origin !== origin) return `clientDataJSON is from ${client.origin}`;
        const auth = bytesOf(body.authenticatorData);
        if (auth.length < 37) return "authenticatorData is too short";
        if (!auth.subarray(0, 32).equals(sha256(rpId))) return "authenticatorData is for another relying party";
        if (!(auth[32] & 0x01)) return "the user was not present";
        if (!(auth[32] & 0x04)) return "the user was not verified";
        return undefined;
    };

    /** Answers a request: `{ status, body, contentType?, cookie? }`. `headers`: lower-case names. */
    const handle = (method, path, headers, text) => {
        if (!path.startsWith("/admin-login/")) return undefined;
        if (path === "/admin-login/state") {
            if (method !== "GET") return refuse(405, "GET only");
            const signedIn = !!sessionOf(headers);
            return { ...json(200, { enrolled: !!s.passkey, armed: armed(), signedIn, authorized: signedIn || s.authorizedOtherwise, rpId, rootHost }), cacheControl: "no-store" };
        }
        if (method !== "POST") return refuse(405, "POST only");
        if (headers.origin !== origin) return refuse(403, "A request to the admin sign-in has to come from the admin page itself.");
        let body;
        try {
            body = text ? JSON.parse(text) : {};
        } catch {
            return refuse(400, "The request is not JSON.");
        }
        if (typeof body !== "object" || body === null) return refuse(400, "The request is not a JSON object.");
        switch (path) {
            case "/admin-login/enroll/begin": {
                if (s.passkey) return refuse(409, "A passkey is already enrolled for this node's admin.");
                if (!armed()) return refuse(409, "Enrolment is not open on this node.");
                if (body.password !== s.password) {
                    s.wrong += 1;
                    return refuse(403, s.wrong >= 5 ? "Wrong password. Enrolment is closed until the node is started again." : "Wrong password.");
                }
                return json(200, {
                    challenge: challenge("enroll"),
                    rpId,
                    rpName: `${rootHost} node admin`,
                    user: { id: b64(Buffer.from("admin")), name: "admin" },
                    pubKeyCredParams: [{ type: "public-key", alg: -7 }],
                    timeout: 300000,
                });
            }
            case "/admin-login/enroll/finish": {
                if (s.passkey) return refuse(409, "A passkey is already enrolled for this node's admin.");
                if (!armed()) return refuse(409, "Enrolment is not open on this node.");
                const lacking = fields(body, ["challenge", "credentialId", "clientDataJSON", "authenticatorData", "publicKey"]);
                if (lacking) return refuse(400, `${lacking} is missing, or is not base64url.`);
                if (body.algorithm !== -7) return refuse(400, "Only ES256 passkeys are accepted.");
                const wrong = checked(body, "webauthn.create", "enroll");
                if (wrong) return refuse(400, `The passkey was not accepted: ${wrong}.`);
                try {
                    const key = crypto.createPublicKey({ key: bytesOf(body.publicKey), format: "der", type: "spki" });
                    if (key.asymmetricKeyType !== "ec" || key.asymmetricKeyDetails?.namedCurve !== "prime256v1") throw new Error("not P-256");
                } catch {
                    return refuse(400, "The passkey was not accepted: its public key is not a P-256 key.");
                }
                s.passkey = { id: body.credentialId, publicKey: body.publicKey };
                s.password = undefined; // Spent.
                return signIn();
            }
            case "/admin-login/begin": {
                if (!s.passkey) return refuse(409, "No passkey is enrolled for this node's admin.");
                return json(200, { challenge: challenge("sign-in"), rpId, credentialIds: [s.passkey.id], timeout: 120000 });
            }
            case "/admin-login/finish": {
                if (!s.passkey) return refuse(403, "No passkey is enrolled for this node's admin.");
                const lacking = fields(body, ["challenge", "credentialId", "clientDataJSON", "authenticatorData", "signature"]);
                if (lacking) return refuse(403, `${lacking} is missing, or is not base64url.`);
                if (body.credentialId !== s.passkey.id) return refuse(403, "That is not the passkey enrolled for this node's admin.");
                const wrong = checked(body, "webauthn.get", "sign-in");
                if (wrong) return refuse(403, `The sign-in was not accepted: ${wrong}.`);
                const signed = Buffer.concat([bytesOf(body.authenticatorData), sha256(bytesOf(body.clientDataJSON))]);
                const key = crypto.createPublicKey({ key: bytesOf(s.passkey.publicKey), format: "der", type: "spki" });
                let good = false;
                try {
                    good = crypto.verify("sha256", signed, key, bytesOf(body.signature));
                } catch {
                    good = false;
                }
                if (!good) return refuse(403, "The sign-in was not accepted: the signature is not the enrolled passkey's.");
                return signIn();
            }
            case "/admin-login/token": {
                // What the page presents to the node's other hosts (`Authorization: Bearer padm.<token>`): ten minutes, and no longer than its session.
                const session = sessionOf(headers);
                if (!session && !s.authorizedOtherwise) return refuse(401, "Not authorized");
                const token = b64(crypto.randomBytes(32));
                s.tokens.set(token, session ?? "");
                return { ...json(200, { token, expires: Math.floor(Date.now() / 1000) + 600 }), cacheControl: "no-store" };
            }
            case "/admin-login/out": {
                const session = sessionOf(headers);
                if (session) s.sessions.delete(session);
                for (const [token, owner] of s.tokens) if (owner === session) s.tokens.delete(token);
                return { status: 204, body: "", cookie: `${COOKIE}=; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age=0` };
            }
            default:
                return refuse(404, "No such route.");
        }
    };

    /**
     * Whether the node would take a request to one of its admin routes for an
     * admin's: it comes with a session's cookie, or with a token the session
     * was given (`Authorization: Bearer padm.<token>`); or the node has no
     * passkey and is not waiting for one, and takes the visitor for an admin
     * by other means. A node that has a passkey, or is armed for one, takes
     * nothing else: that is what a tab left open meets after the node was
     * started again, or its session ended.
     */
    const admits = (headers) => {
        if (sessionOf(headers)) return true;
        const bearer = /^Bearer padm\.(.+)$/.exec(headers.authorization ?? "");
        if (bearer && s.tokens.has(bearer[1])) return true;
        return !s.passkey && !armed() && s.authorizedOtherwise;
    };
    /** The node is started again: no passkey, no session, no token, and armed with `password` (none: not armed). */
    const restart = ({ password: next } = {}) => {
        s.password = typeof next === "string" && next.length >= 16 ? next : undefined;
        s.wrong = 0;
        s.passkey = undefined;
        s.challenges.clear();
        s.sessions.clear();
        s.tokens.clear();
    };
    /** Every session ends (expired, signed out in another tab): the passkey stays. */
    const revoke = () => {
        s.sessions.clear();
        s.tokens.clear();
    };

    return {
        handle,
        admits,
        restart,
        revoke,
        origin,
        rpId,
        /** What the stand-in holds, for a test to look at or to set (`authorizedOtherwise`, `passkey`, ...). */
        state: s,
        armed,
    };
};
