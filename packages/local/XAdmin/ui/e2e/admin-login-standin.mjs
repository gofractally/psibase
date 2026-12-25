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
//
// THE NODE'S VAULT, AS FAR AS THE PAGE SEES IT (rust/node/psinode/VAULT.md,
// section 2): `begin` gives a P-256 key of the stand-in's and a nonce, and
// `finish` opens the box that came with the assertion and answers `vault`:
// "made" for the first unlock secret it is shown, "unlocked" for the same
// one again, the vault's one sentence for another or for a box that does
// not open, "no-prf" for no box, "waiting" when `state.vaultWaiting` is
// set. `GET /vault` says `none`, `locked` or `unlocked` (and `development`)
// to a visitor the stand-in takes for an admin; `lockVault()` is a restart
// of the node, or an admin's lock. The real vault's rules (admins,
// approval, the master key) are not here.
//
// A CHANGE TO THE VAULT, AS FAR AS A TEST NODE'S PAGE NEEDS IT: `POST
// /vault/set-secret` and `/vault/remove-secret`, with x-admin's rule of
// who is asked for a touch (`touchAsked` below). The stand-in gives no
// challenge for a touch, so a change that needs one is always refused
// here: what it shows is a change that needs none. `GET /vault` lists the
// names that are set.
//
// AN ADMIN WHOSE WAY IN IS A SECRET KEY (gofractally/psibase#3019): the four
// `/admin-login/key/...` routes, as the node's are described: the one-time
// password (the same five wrong tries as a passkey's enrolment), a
// challenge that is used once and for what it was given for, and a proof
// that is checked with the public key that was enrolled BEFORE the vault
// is asked anything: the signature over the label, the purpose, this
// host, the challenge and the hash of the box. A `begin` gives the
// challenge and the vault's, and nothing made from the key. A node whose
// admin is a key refuses the passkey's two routes, and the other way round.
import crypto from "node:crypto";

const B64URL = /^[A-Za-z0-9_-]+$/;
const b64 = (bytes) => Buffer.from(bytes).toString("base64url");
const bytesOf = (text) => Buffer.from(text, "base64url");
const sha256 = (bytes) => crypto.createHash("sha256").update(bytes).digest();

const COOKIE = "__Host-ADMIN";

export const VAULT_REFUSAL = "this passkey cannot unlock the node's vault";
export const KEY_REFUSAL = "This is not the secret key of this node's admin";
const KEY_PROOF = "psibase node admin key proof v1";
const UNLOCK_BOX = Buffer.from("psibase node vault unlock box v1");

/** What was sealed to `key` (an ECDH object) with `context`, or nothing: the vault's `open_box`. */
const openBox = (key, context, boxed) => {
    if (boxed.length < 65 + 12 + 16) return undefined;
    try {
        const sender = boxed.subarray(0, 65);
        const aes = crypto.hkdfSync("sha256", key.computeSecret(sender), context, Buffer.concat([UNLOCK_BOX, sender, key.getPublicKey()]), 32);
        const cipher = crypto.createDecipheriv("aes-256-gcm", Buffer.from(aes), boxed.subarray(65, 77));
        cipher.setAAD(context);
        cipher.setAuthTag(boxed.subarray(boxed.length - 16));
        return Buffer.concat([cipher.update(boxed.subarray(77, boxed.length - 16)), cipher.final()]);
    } catch {
        return undefined;
    }
};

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
        /** The vault's challenges given with a sign-in's: challenge > { key, nonce }. */
        vaultChallenges: new Map(),
        /** SHA-256 (hex) of the unlock secret the vault was made with; nothing: no vault yet. */
        vaultSecret: undefined,
        /** A sign-in unlocked it, and nothing locked it since. */
        vaultUnlocked: false,
        /** The node's development secret unlocked the vault. */
        vaultDevelopment: false,
        /** The node has no `/vault` route (a node without a vault). */
        vaultAbsent: false,
        /** The enrolled passkey is one the vault only records. */
        vaultWaiting: false,
        /** The vault gives no challenge (a node whose vault cannot be read). */
        vaultSilent: false,
        /** What `finish` said of the vault, each time. */
        vaultAnswers: [],
        /** The names under which a secret is set. */
        vaultSecrets: new Set(),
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
    /** `vault`: what the vault said of a sign-in with the passkey; an enrolment has none. */
    const signIn = (vault) => {
        const value = b64(crypto.randomBytes(24));
        s.sessions.add(value);
        if (vault !== undefined) s.vaultAnswers.push(vault);
        return json(200, { signedIn: true, ...(vault !== undefined ? { vault } : {}) }, `${COOKIE}=${value}; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age=43200`);
    };
    const vaultChallenge = (made) => {
        if (s.vaultSilent) return {};
        const key = crypto.createECDH("prime256v1");
        key.generateKeys();
        const nonce = crypto.randomBytes(32);
        s.vaultChallenges.set(made, { key, nonce });
        return { vault: { publicKey: b64(key.getPublicKey()), nonce: b64(nonce) } };
    };
    /** What the vault says of the box a sign-in brought, with the challenge that was kept for it. */
    const unlock = (kept, box) => {
        if (!kept) return "the node's vault gave no challenge for this sign-in";
        if (box === undefined) return "no-prf";
        const secret = typeof box === "string" && B64URL.test(box) ? openBox(kept.key, kept.nonce, bytesOf(box)) : undefined;
        if (!secret || secret.length !== 32) return VAULT_REFUSAL;
        if (s.vaultWaiting) return "waiting";
        const mark = sha256(secret).toString("hex");
        if (!s.vaultSecret) {
            s.vaultSecret = mark;
            s.vaultUnlocked = true;
            return "made";
        }
        if (s.vaultSecret !== mark) return VAULT_REFUSAL;
        s.vaultUnlocked = true;
        return "unlocked";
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

    /** Whether `body.signature` is the proof of the key whose public half is `publicKey` (base64url, DER), for `purpose`, here, with the challenge and the box of `body`. */
    const proven = (body, purpose, publicKey) => {
        const box = typeof body.box === "string" && B64URL.test(body.box) ? bytesOf(body.box) : Buffer.alloc(0);
        const zero = Buffer.from([0]);
        const message = Buffer.concat([Buffer.from(KEY_PROOF), zero, Buffer.from(purpose), zero, Buffer.from(rpId), zero, Buffer.from(body.challenge), zero, sha256(box)]);
        try {
            const key = crypto.createPublicKey({ key: bytesOf(publicKey), format: "der", type: "spki" });
            if (key.asymmetricKeyType !== "ec" || key.asymmetricKeyDetails?.namedCurve !== "prime256v1") return false;
            const signature = bytesOf(body.signature);
            return signature.length === 64 && crypto.verify("sha256", message, { key, dsaEncoding: "ieee-p1363" }, signature);
        } catch {
            return false;
        }
    };
    /** A challenge of this kind, taken: true once. */
    const taken = (made, kind) => s.challenges.get(made) === kind && s.challenges.delete(made);

    /** What `GET /vault` answers, and a change to the vault after it. */
    const vaultView = () => {
        const state = s.vaultDevelopment || s.vaultUnlocked ? "unlocked" : s.vaultSecret ? "locked" : "none";
        return { state, development: s.vaultDevelopment, admins: [], keys: [], secrets: [...s.vaultSecrets], thisCredential: null, canUnlock: false, why: null };
    };

    /** Answers a request: `{ status, body, contentType?, cookie? }`. `headers`: lower-case names. */
    const handle = (method, path, headers, text) => {
        if (path === "/vault") {
            if (s.vaultAbsent) return refuse(404, "No such route");
            if (method !== "GET") return refuse(405, "GET only");
            if (!sessionOf(headers) && !s.authorizedOtherwise) return refuse(401, "Not authorized");
            return { ...json(200, vaultView()), cacheControl: "no-store" };
        }
        if (path === "/vault/set-secret" || path === "/vault/remove-secret") {
            if (s.vaultAbsent) return refuse(404, "No such route");
            if (method !== "POST") return refuse(405, "POST only");
            // An admin's session counts on a request of the admin page's own.
            const session = headers.origin === origin ? sessionOf(headers) : undefined;
            if (!session && !s.authorizedOtherwise) return refuse(401, "Not authorized");
            if (!session && !s.vaultDevelopment) return refuse(403, "Only a session of an admin passkey, from the admin page, administers the node's vault");
            // WHO IS ASKED FOR A TOUCH (x-admin, AdminLogin.cpp, `serveVault`): a session that a passkey or a secret
            // key made, on every node; an admin by other means on a test node is asked for none.
            const touchAsked = !!session || !s.vaultDevelopment;
            const sets = path === "/vault/set-secret";
            let body;
            try {
                body = JSON.parse(text);
            } catch {
                body = undefined;
            }
            const shape = `Expected {"label"${sets ? ', "value"' : ""}${touchAsked ? ', "touch": {"nonce", "box"}' : ""}} and nothing else`;
            if (typeof body !== "object" || body === null || Object.keys(body).length !== 1 + (sets ? 1 : 0) + (touchAsked ? 1 : 0)) return refuse(400, shape);
            if (typeof body.label !== "string" || sets !== (typeof body.value === "string") || touchAsked !== (body.touch !== undefined)) return refuse(400, shape);
            // (No touch is one of the stand-in's: it gives no challenge for one.)
            if (touchAsked) return refuse(403, VAULT_REFUSAL);
            if (sets) s.vaultSecrets.add(body.label);
            else s.vaultSecrets.delete(body.label);
            return json(200, vaultView());
        }
        if (!path.startsWith("/admin-login/")) return undefined;
        if (path === "/admin-login/state") {
            if (method !== "GET") return refuse(405, "GET only");
            const signedIn = !!sessionOf(headers);
            return { ...json(200, { enrolled: !!s.passkey, armed: armed(), keyAdmin: !!s.passkey?.key, signedIn, authorized: signedIn || s.authorizedOtherwise, rpId, rootHost }), cacheControl: "no-store" };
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
                if (s.passkey?.key) return refuse(409, "This node's admin signs in with a secret key");
                if (s.passkey) return refuse(409, "A passkey is already enrolled for this node's admin.");
                if (!armed()) return refuse(409, "Enrolment is not open on this node.");
                if (body.password !== s.password) {
                    s.wrong += 1;
                    return refuse(403, s.wrong >= 5 ? "Wrong password. Enrolment is closed until the node is started again." : "Wrong password.");
                }
                const made = challenge("enroll");
                return json(200, {
                    challenge: made,
                    rpId,
                    rpName: `${rootHost} node admin`,
                    user: { id: b64(Buffer.from("admin")), name: "admin" },
                    pubKeyCredParams: [{ type: "public-key", alg: -7 }],
                    timeout: 300000,
                    ...vaultChallenge(made),
                });
            }
            case "/admin-login/enroll/finish": {
                if (s.passkey) return refuse(409, "A passkey is already enrolled for this node's admin.");
                if (!armed()) return refuse(409, "Enrolment is not open on this node.");
                const lacking = fields(body, ["challenge", "credentialId", "clientDataJSON", "authenticatorData", "publicKey"]);
                if (lacking) return refuse(400, `${lacking} is missing, or is not base64url.`);
                if (body.algorithm !== -7) return refuse(400, "Only ES256 passkeys are accepted.");
                const kept = s.vaultChallenges.get(body.challenge);
                s.vaultChallenges.delete(body.challenge);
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
                // A passkey that gave its secret at its making: the vault is asked with the enrolment.
                return signIn(body.box !== undefined && kept ? unlock(kept, body.box) : undefined);
            }
            case "/admin-login/key/enroll/begin": {
                if (s.passkey) return refuse(409, s.passkey.key ? "This node's admin is already set up" : "This node's admin signs in with a passkey");
                if (!armed()) return refuse(409, "Enrolment is not open on this node.");
                if (body.password !== s.password) {
                    // (The passkey's counter: five wrong tries in all, by either route.)
                    s.wrong += 1;
                    return refuse(403, s.wrong >= 5 ? "Wrong password. Enrolment is closed until the node is started again." : "Wrong password.");
                }
                const made = challenge("key-enroll");
                return json(200, { challenge: made, rpId, ...vaultChallenge(made) });
            }
            case "/admin-login/key/enroll/finish": {
                if (s.passkey) return refuse(409, s.passkey.key ? "This node's admin is already set up" : "This node's admin signs in with a passkey");
                if (!armed()) return refuse(409, "Enrolment is not open on this node.");
                const lacking = fields(body, ["challenge", "publicKey", "signature"]);
                if (lacking) return refuse(400, `${lacking} is missing, or is not base64url.`);
                const kept = s.vaultChallenges.get(body.challenge);
                s.vaultChallenges.delete(body.challenge);
                if (!taken(body.challenge, "key-enroll")) return refuse(400, "The challenge was not given for a set-up by secret key, was used, or has expired.");
                if (!proven(body, "enroll", body.publicKey)) return refuse(400, "The secret key's proof was not accepted.");
                s.passkey = { id: b64(sha256(bytesOf(body.publicKey))), publicKey: body.publicKey, key: true };
                s.password = undefined; // Spent.
                return signIn(body.box !== undefined && kept ? unlock(kept, body.box) : undefined);
            }
            case "/admin-login/key/begin": {
                if (!s.passkey?.key) return refuse(409, s.passkey ? "This node's admin signs in with a passkey" : "This node has no admin yet");
                const made = challenge("key-sign-in");
                // The challenge and the vault's: nothing that is made from the key.
                return json(200, { challenge: made, rpId, ...vaultChallenge(made) });
            }
            case "/admin-login/key/finish": {
                if (!s.passkey?.key) return refuse(409, s.passkey ? "This node's admin signs in with a passkey" : "This node has no admin yet");
                const lacking = fields(body, ["challenge", "signature"]);
                if (lacking) return refuse(403, `${lacking} is missing, or is not base64url.`);
                const kept = s.vaultChallenges.get(body.challenge);
                s.vaultChallenges.delete(body.challenge);
                if (!taken(body.challenge, "key-sign-in")) return refuse(403, "The challenge was not given for a sign-in by secret key, was used, or has expired.");
                // The proof first: a key that is not the admin's does not reach the vault.
                if (!proven(body, "sign-in", s.passkey.publicKey)) return refuse(403, KEY_REFUSAL);
                s.vaultAsked = (s.vaultAsked ?? 0) + 1;
                return signIn(unlock(kept, body.box));
            }
            case "/admin-login/begin": {
                if (s.passkey?.key) return refuse(409, "This node's admin signs in with a secret key");
                if (!s.passkey) return refuse(409, "No passkey is enrolled for this node's admin.");
                const made = challenge("sign-in");
                return json(200, { challenge: made, rpId, credentialIds: [s.passkey.id], timeout: 120000, ...vaultChallenge(made) });
            }
            case "/admin-login/finish": {
                if (s.passkey?.key) return refuse(409, "This node's admin signs in with a secret key");
                if (!s.passkey) return refuse(403, "No passkey is enrolled for this node's admin.");
                const lacking = fields(body, ["challenge", "credentialId", "clientDataJSON", "authenticatorData", "signature"]);
                if (lacking) return refuse(403, `${lacking} is missing, or is not base64url.`);
                if (body.credentialId !== s.passkey.id) return refuse(403, "That is not the passkey enrolled for this node's admin.");
                // Kept with the sign-in's challenge, and gone with it.
                const kept = s.vaultChallenges.get(body.challenge);
                s.vaultChallenges.delete(body.challenge);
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
                return signIn(unlock(kept, body.box));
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
        s.vaultChallenges.clear();
        s.sessions.clear();
        s.tokens.clear();
    };
    /** The vault is locked (the node was started again, or an admin locked it): the sessions stay. */
    const lockVault = () => {
        s.vaultUnlocked = false;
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
        lockVault,
        origin,
        rpId,
        /** What the stand-in holds, for a test to look at or to set (`authorizedOtherwise`, `passkey`, ...). */
        state: s,
        armed,
    };
};
