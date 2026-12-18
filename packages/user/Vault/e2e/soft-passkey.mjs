// A SOFTWARE PASSKEY for a browser that has no virtual passkey device to be driven (WebKit in Playwright has none;
// Chromium's is used through its own protocol, Home ui/e2e/lib.mjs).
//
// THIS IS A STAND-IN, NOT A BROWSER'S AUTHENTICATOR. `navigator.credentials.create` and `.get` are replaced in every
// page and frame of the context by script; the passkeys are kept by the walk's own process (one "device" per
// context), so that a passkey made on one page is there on another, as a device's is. What it does as a device
// does: one passkey per site and user id (a second one made for the same user id REPLACES the first, as a password
// manager does), a P-256 key that really signs (authenticator data and client data as the standard lays them out),
// a secret per passkey and input (`prf`: one answer per input asked; the vault asks one, `first`), and the user handle with each use. What it does not do: any dialog, any
// choice by a person (the passkey made last for the site is "chosen"), attestation (the attestation object is
// empty), large blobs, any rule of the browser about who may ask (a frame, a page without a press), and anything
// Safari's own password manager decides. A walk that passes with it says the PAGES do their part; it says nothing
// of what a real device shows.
//
//   const device = await softPasskeys(context, { prf: true });
//   device.passkeys()            what the device holds: [{ id, rpId, userId, name, uses }]
//   device.asked                 every request, in order: { op, rpId, origin, top, ok }
//
// `prf: false`: a passkey that signs and gives no secret (the vault then works with a password; passkey/fallback.ts).
// `needsPress: true`: a request made by a page nobody pressed anything on is refused at once, as a browser that
// wants the visitor's touch first refuses it.
import { createHash, createHmac, generateKeyPairSync, randomBytes, sign } from "node:crypto";

const b64u = (bytes) => Buffer.from(bytes).toString("base64url");
const un64 = (text) => Buffer.from(String(text ?? ""), "base64url");
const sha256 = (bytes) => createHash("sha256").update(bytes).digest();

/** In the page: the two calls, answered by the walk's process through `__softPasskey`. */
const inPage = () => {
    // (Replaced where every credentials object of this window finds them: a window opened by another is seen to keep
    // what was put on it while its first, empty document is replaced, and to get a new credentials object.)
    if (!navigator.credentials) return;
    const where = Object.getPrototypeOf(navigator.credentials);
    if (where.__soft) return;
    where.__soft = true;
    const b64u = (buffer) => {
        const bytes = buffer instanceof ArrayBuffer ? new Uint8Array(buffer) : new Uint8Array(buffer.buffer, buffer.byteOffset, buffer.byteLength);
        let binary = "";
        for (const b of bytes) binary += String.fromCharCode(b);
        return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
    };
    const un64 = (text) => Uint8Array.from(atob(text.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0)).buffer;
    const refuse = (name, message) => {
        throw new DOMException(message, name);
    };
    const top = () => {
        try {
            return window.top === window ? location.origin : (location.ancestorOrigins?.[location.ancestorOrigins.length - 1] ?? "(a frame)");
        } catch {
            return "(a frame)";
        }
    };
    const ask = async (request) => {
        const answer = JSON.parse(
            await window.__softPasskey(JSON.stringify({ ...request, origin: location.origin, rpId: location.hostname, top: top(), pressed: navigator.userActivation?.isActive ?? true })),
        );
        if (answer.error) refuse(answer.error, answer.message ?? "The request was refused.");
        return answer;
    };
    const credentialOf = (answer, response) => ({
        type: "public-key",
        id: answer.id,
        rawId: un64(answer.id),
        authenticatorAttachment: "platform",
        response,
        getClientExtensionResults: () => ({
            ...(answer.prf ? { prf: { ...(answer.prf.enabled !== undefined ? { enabled: answer.prf.enabled } : {}), ...(answer.prf.first ? { results: { first: un64(answer.prf.first), ...(answer.prf.second ? { second: un64(answer.prf.second) } : {}) } } : {}) } } : {}),
        }),
    });
    const prfInput = (options) => {
        const asked = options?.extensions?.prf?.eval;
        return asked?.first ? { first: b64u(asked.first), ...(asked.second ? { second: b64u(asked.second) } : {}) } : undefined;
    };
    where.create = async (options) => {
        const pk = options?.publicKey;
        if (!pk) refuse("NotSupportedError", "Only passkeys are made here.");
        const answer = await ask({ op: "create", userId: b64u(pk.user.id), name: pk.user.name, challenge: b64u(pk.challenge), prfInput: prfInput(pk) });
        return credentialOf(answer, {
            clientDataJSON: un64(answer.clientDataJSON),
            attestationObject: new ArrayBuffer(0),
            getPublicKey: () => un64(answer.spki),
            getPublicKeyAlgorithm: () => -7,
            getAuthenticatorData: () => un64(answer.authenticatorData),
            getTransports: () => ["internal"],
        });
    };
    where.get = async (options) => {
        const pk = options?.publicKey;
        if (!pk) refuse("NotSupportedError", "Only passkeys are used here.");
        const answer = await ask({ op: "get", allow: (pk.allowCredentials ?? []).map((c) => b64u(c.id)), challenge: b64u(pk.challenge), prfInput: prfInput(pk), immediate: options.uiMode === "immediate" });
        return credentialOf(answer, {
            clientDataJSON: un64(answer.clientDataJSON),
            authenticatorData: un64(answer.authenticatorData),
            signature: un64(answer.signature),
            userHandle: un64(answer.userId),
        });
    };
};

/** One device for `context`. */
export const softPasskeys = async (context, { prf = true, needsPress = false } = {}) => {
    const held = [];
    const asked = [];
    const authenticatorData = (rpId, made, uses) => {
        const count = Buffer.alloc(4);
        count.writeUInt32BE(uses);
        // user present, user verified (and, when made, "attested credential data follows", though none does: see the head)
        return Buffer.concat([sha256(Buffer.from(rpId)), Buffer.from([made ? 0x45 : 0x05]), count]);
    };
    const answer = (request) => {
        const note = { op: request.op, rpId: request.rpId, origin: request.origin, top: request.top, ok: false };
        asked.push(note);
        if (needsPress && !request.pressed) return { error: "NotAllowedError", message: "The visitor has not pressed anything on this page." };
        const clientDataJSON = Buffer.from(JSON.stringify({ type: request.op === "create" ? "webauthn.create" : "webauthn.get", challenge: request.challenge, origin: request.origin, crossOrigin: request.top !== request.origin }));
        // (One answer per input asked, as a device's hmac-secret gives: the second only where a second was asked.)
        const answerTo = (passkey, input) => b64u(createHmac("sha256", passkey.prfKey).update(un64(input)).digest());
        const secretOf = (passkey) => (prf && request.prfInput?.first ? { first: answerTo(passkey, request.prfInput.first), ...(request.prfInput.second ? { second: answerTo(passkey, request.prfInput.second) } : {}) } : undefined);
        if (request.op === "create") {
            const at = held.findIndex((p) => p.rpId === request.rpId && p.userId === request.userId);
            if (at >= 0) held.splice(at, 1);
            const pair = generateKeyPairSync("ec", { namedCurve: "P-256" });
            const passkey = { id: b64u(randomBytes(16)), rpId: request.rpId, userId: request.userId, name: request.name, prfKey: randomBytes(32), key: pair.privateKey, spki: pair.publicKey.export({ type: "spki", format: "der" }), uses: 0, replaced: at >= 0 };
            held.push(passkey);
            note.ok = true;
            note.id = passkey.id;
            const answers = secretOf(passkey);
            return { id: passkey.id, clientDataJSON: b64u(clientDataJSON), authenticatorData: b64u(authenticatorData(request.rpId, true, 0)), spki: b64u(passkey.spki), ...(prf ? { prf: { enabled: true, ...(answers ?? {}) } } : {}) };
        }
        const mine = held.filter((p) => p.rpId === request.rpId && (request.allow.length === 0 || request.allow.includes(p.id)));
        const passkey = mine[mine.length - 1];
        if (!passkey) return { error: "NotAllowedError", message: "The device has no passkey for this site." };
        passkey.uses += 1;
        const data = authenticatorData(request.rpId, false, passkey.uses);
        const signature = sign("sha256", Buffer.concat([data, sha256(clientDataJSON)]), passkey.key);
        note.ok = true;
        note.id = passkey.id;
        const answers = secretOf(passkey);
        return { id: passkey.id, clientDataJSON: b64u(clientDataJSON), authenticatorData: b64u(data), signature: b64u(signature), userId: passkey.userId, ...(answers ? { prf: answers } : {}) };
    };
    await context.exposeBinding("__softPasskey", (_source, text) => JSON.stringify(answer(JSON.parse(text))));
    await context.addInitScript(inPage);
    return {
        asked,
        passkeys: () => held.map(({ id, rpId, userId, name, uses, replaced }) => ({ id, rpId, userId, name, uses, replaced })),
    };
};
