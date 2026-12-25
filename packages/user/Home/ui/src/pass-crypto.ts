// Home's offline pass format. A per-admission key has ONLY the ECDSA sign usage.
// The app gets its public key. Signatures go to the trusted display, never the frame.
const utf8 = new TextEncoder();
const bytes = (size: number) => crypto.getRandomValues(new Uint8Array(size));
const hex = (value: Uint8Array) => Array.from(value, (n) => n.toString(16).padStart(2, "0")).join("");
const utf = (text: string) => utf8.encode(text);
export const tagOf = async (text: string) => hex(new Uint8Array(await crypto.subtle.digest("SHA-256", utf(text))));
export const saltOf = () => bytes(16);
export const nonce = () => hex(bytes(16));

export type Box = { iv: Uint8Array<ArrayBuffer>; encrypted: ArrayBuffer };
export const derive = async (pin: string, salt: Uint8Array<ArrayBuffer>) => {
    if (!/^\d{6,16}$/.test(pin)) throw new Error("Enter 6 to 16 digits.");
    const material = await crypto.subtle.importKey("raw", utf(pin), "PBKDF2", false, ["deriveKey"]);
    return crypto.subtle.deriveKey({ name: "PBKDF2", hash: "SHA-256", iterations: 600000, salt }, material, { name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
};

export const seal = async (key: CryptoKey, scope: string, value: string): Promise<Box> => {
    const iv = bytes(12);
    const encrypted = await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: utf(scope) }, key, utf(value));
    return { iv, encrypted };
};

export const open = async (key: CryptoKey, scope: string, box: Box) => {
    const data = await crypto.subtle.decrypt({ name: "AES-GCM", iv: box.iv, additionalData: utf(scope) }, key, box.encrypted);
    return new TextDecoder().decode(data);
};

export const makeKey = async () => {
    const { privateKey, publicKey } = await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, false, ["sign"]);
    const point = new Uint8Array(await crypto.subtle.exportKey("raw", publicKey));
    const compressed = point.slice(0, 33);
    compressed[0] = 2 + (point[64] & 1);
    return { privateKey, publicKey: hex(compressed) };
};

// P-256 group order. Web Crypto returns 32-byte r and 32-byte s, big endian.
// Psibase requires the canonical member of the two representations.
const ORDER = 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551n;
export const canonical = (signature: ArrayBuffer) => {
    const raw = new Uint8Array(signature);
    if (raw.length !== 64) throw new Error("Unexpected signature format.");
    let s = BigInt("0x" + hex(raw.subarray(32)));
    if (s > ORDER / 2n) {
        s = ORDER - s;
        for (let i = 63; i >= 32; --i, s >>= 8n) raw[i] = Number(s & 255n);
    }
    return raw;
};

export const statement = (context: string, issuedAt: number) => {
    if (!/^[a-f0-9]{64}$/.test(context)) throw new Error("The saved admission is incomplete.");
    if (!Number.isInteger(issuedAt) || issuedAt <= 0 || issuedAt > 0xffffffff) throw new Error("Check your phone’s clock.");
    const message = new Uint8Array(52);
    message.set(utf("tickets/admit/v1"));
    for (let i = 0; i < 32; i++) message[16 + i] = parseInt(context.slice(i * 2, i * 2 + 2), 16);
    new DataView(message.buffer).setUint32(48, issuedAt, true);
    return message;
};

export const present = async (key: CryptoKey, nftId: number, context: string) => {
    const issuedAt = Math.floor(Date.now() / 1000);
    const proof = await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, key, statement(context, issuedAt));
    const payload = new Uint8Array(72);
    const view = new DataView(payload.buffer);
    view.setUint32(0, nftId, true);
    view.setUint32(4, issuedAt, true);
    payload.set(canonical(proof), 8);
    return { payload, issuedAt };
};

export const remaining = (issuedAt: number, now: number) => {
    const age = Math.floor(now / 1000) - issuedAt;
    return age < 0 ? 0 : Math.max(0, 60 - age);
};
