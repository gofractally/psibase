// A two-minute authorization, followed by a separate two-minute completion.
// The passkey ceremony itself can take longer. Only public keys go back to
// Home. A sealed grant and signed proofs wait in this tab at Vault, encrypted
// until the same Home round reports the result of account creation.
import { fromB64Url, toB64Url } from "../enter/transport";
import { putFor, takeFor } from "../transit";
import { inviteAddress } from "./invite";

type Pair = { owner: { key: string; seq: string }; active: { key: string; seq: string } };
export type Pending = {
    madeAt?: number;
    sealed?: { message: string; key: string };
    login: string;
    signedAt: number;
    guest?: string;
    credentialId: string;
    manual: boolean;
};

const utf8 = new TextEncoder();
// Private, versioned Vault state in one tab. Integers are little-endian.
// v1: version u8, manual u8, timestamp u64, lock revision plus one u64
// (zero means absent), then five u16-length strings in the order below.
function encodePending(state: Pending) {
    const parts = [state.login, state.credentialId, state.guest ?? "", state.sealed?.message ?? "", state.sealed?.key ?? ""].map((p) => utf8.encode(p));
    const out = new Uint8Array(18 + parts.reduce((n, p) => n + 2 + p.length, 0));
    const view = new DataView(out.buffer);
    out[0] = 1;
    out[1] = Number(state.manual);
    view.setBigUint64(2, BigInt(state.signedAt), true);
    view.setBigUint64(10, state.madeAt === undefined ? 0n : BigInt(state.madeAt) + 1n, true);
    let at = 18;
    for (const p of parts) {
        if (p.length > 16384) throw new Error("Oversized grant");
        view.setUint16(at, p.length, true);
        out.set(p, at + 2);
        at += 2 + p.length;
    }
    return out;
}

function decodePending(bytes: ArrayBuffer): Pending {
    const view = new DataView(bytes);
    const text = new TextDecoder("utf-8", { fatal: true });
    if (bytes.byteLength < 28 || view.getUint8(0) !== 1 || view.getUint8(1) > 1) throw new Error("Invalid confirmation");
    let at = 18;
    const read = () => {
        const n = view.getUint16(at, true);
        if (n > 16384) throw new Error("Oversized grant");
        const field = text.decode(new Uint8Array(bytes, at + 2, n));
        at += 2 + n;
        return field;
    };
    const login = read(), credentialId = read(), guest = read(), message = read(), key = read();
    const signedAt = Number(view.getBigUint64(2, true));
    const revision = Number(view.getBigUint64(10, true));
    if (at !== bytes.byteLength || !login || !credentialId || !!message !== !!key ||
        !Number.isSafeInteger(signedAt) || !Number.isSafeInteger(revision)) throw new Error("Invalid confirmation");
    return { login, credentialId, guest: guest || undefined, manual: !!view.getUint8(1), signedAt,
        madeAt: revision ? revision - 1 : undefined, sealed: message ? { message, key } : undefined };
}


export async function round(address: string) {
    const url = new URL(address);
    const host = location.host.slice(location.host.indexOf(".") + 1);
    const match = /^#join=(i[a-f0-9]{20})\.[A-Za-z0-9_-]{22}$/.exec(url.hash);
    if (!match || url.href !== address || url.origin !== location.origin || url.username || url.password ||
        url.pathname !== "/passkey.html" || url.searchParams.get("do") !== "invite" ||
        url.searchParams.get("app") !== "home" || !inviteAddress(url.searchParams.get("return"), host, location.protocol))
        throw new Error("Invalid invitation destination");
    const bind = toB64Url(new Uint8Array(await crypto.subtle.digest("SHA-256", utf8.encode(address))));
    const slot = match[1];
    const storage = "invite:" + slot;
    return { slot, bind, storage };
}
type Round = Awaited<ReturnType<typeof round>>;

// One connection per frame, only after the normal enter/frame origin check.
// Never release the wrapping key to Home, even when it asks for the public keys.
export function inviteRelay() {
    let issued: { bind: string; key: string } | undefined;
    return async ({ stage, address, created }: { stage?: unknown; address?: unknown; created?: unknown }, begin: () => Promise<object>) => {
        if (typeof address !== "string") throw new Error("Missing destination");
        const { slot, bind } = await round(address);
        const ok = { type: "enter/invited", stage };
        if (stage === "begin") {
            const prepared = await begin();
            if (!("type" in prepared) || prepared.type !== "enter/begun" || !(await putFor("intent", "b" + slot, bind))) throw new Error("Cannot begin");
            return ok;
        }
        if (stage === "keys" && !issued) {
            const [digest, key, owner, active] = (await takeFor("keys", "p" + slot) ?? "").split(".");
            if (digest !== bind || !key || !owner || !active) throw new Error("Missing public keys");
            issued = { bind, key };
            return { ...ok, owner: { key: owner, seq: "0" }, active: { key: active, seq: "0" } };
        }
        if (stage === "complete" && issued?.bind === bind && typeof created === "boolean") {
            const value = [bind, issued.key, created ? "1" : "0"].join(".");
            issued = undefined;
            if (await putFor("intent", "f" + slot, value)) return ok;
        }
        throw new Error("No matching invitation");
    };
}

export async function authorized(r: Round) {
    return (await takeFor("intent", "b" + r.slot)) === r.bind;
}

export async function suspend(r: Round, keys: Pair, state: Pending) {
    if (keys.owner.seq !== "0" || keys.active.seq !== "0") throw new Error("Unexpected key sequence");
    const secret = crypto.getRandomValues(new Uint8Array(32));
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const key = await crypto.subtle.importKey("raw", secret, "AES-GCM", false, ["encrypt"]);
    // Private to this Vault document pair. No passkey secret or root key is serialized.
    const clear = encodePending(state);
    const body = await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: utf8.encode(r.bind) }, key, clear);
    clear.fill(0);
    sessionStorage.setItem(r.storage, toB64Url(new Uint8Array([...iv, ...new Uint8Array(body)])));
    const packet = [r.bind, toB64Url(secret), keys.owner.key, keys.active.key].join(".");
    secret.fill(0);
    if (!(await putFor("keys", "p" + r.slot, packet))) {
        sessionStorage.removeItem(r.storage);
        throw new Error("Could not deliver public keys");
    }
}

export async function resume(r: Round) {
    const [bind, raw, created] = (await takeFor("intent", "f" + r.slot) ?? "").split(".");
    const saved = sessionStorage.getItem(r.storage);
    if (!saved || bind !== r.bind || !raw || (created !== "0" && created !== "1")) throw new Error("Missing confirmation");
    sessionStorage.removeItem(r.storage);
    const key = await crypto.subtle.importKey("raw", Uint8Array.from(fromB64Url(raw)), "AES-GCM", false, ["decrypt"]);
    const data = Uint8Array.from(fromB64Url(saved));
    const bytes = await crypto.subtle.decrypt({ name: "AES-GCM", iv: data.slice(0, 12), additionalData: utf8.encode(r.bind) }, key, data.slice(12));
    const state = decodePending(bytes);
    new Uint8Array(bytes).fill(0);
    const age = Date.now() - state.signedAt;
    if (age < 0 || age > 120_000) throw new Error("Confirmation expired");
    return { state, created: created === "1" };
}
