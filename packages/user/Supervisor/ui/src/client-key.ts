import { type DeviceStorage, ResponseFailure } from "./device-storage";

// The item's name, its encoding (32 bytes, base64url without padding) and the lock
// are mirrored by the read-only reader host/token-reader.ts, which takes the lock
// in SHARED mode: change both or neither.
const CLIENT_KEY_NAME = "HOSTDB-KEY";
const CLIENT_KEY_LOCK = "hostdb-client-key";
const CLIENT_KEY_BYTES = 32;

const CLIENT_KEY_BASE64URL = { alphabet: "base64url" } as const;
// 32 bytes as base64url without padding: 43 characters of its alphabet.
const CLIENT_KEY_TEXT = /^[A-Za-z0-9_-]{43}$/;

// What a person reads where the start fails because the browser keeps no
// key: a failed start gives the page the failure's own words.
const NOT_KEPT =
    "This browser has not kept what this network needs to remember you here. Try again. If it happens again, allow cookies for this site.";

/** A storage whose node says what stands. */
type KeepingStorage = DeviceStorage & Required<Pick<DeviceStorage, "keep">>;

const keeps = (storage: DeviceStorage): storage is KeepingStorage =>
    storage.keep !== undefined;

/** The key a text is, or nothing where there is no text or it is not a key. */
const keyOf = (stored: string | undefined): Uint8Array | undefined =>
    stored !== undefined && CLIENT_KEY_TEXT.test(stored)
        ? Uint8Array.fromBase64(stored, CLIENT_KEY_BASE64URL)
        : undefined;

/** The node gave no answer: the request failed, or the node answered 5xx. */
const unanswered = (err: unknown): boolean =>
    !(err instanceof ResponseFailure) || err.status >= 500;

let clientKey: Uint8Array | undefined;

/**
 * The key that stands in the browser by the node's word, or nothing where
 * the browser keeps none.
 *
 * A candidate is made and the node is asked to keep it. A key that stands is
 * the key, and the same request has renewed it. A value that stands and is
 * not a key is replaced by the candidate. Where none stood, or after the
 * replacing, a second request asks what stands then: the candidate, or a key
 * another document set between the two requests. A browser that carries none
 * to the second request keeps no such cookie.
 */
async function standingKey(
    storage: KeepingStorage,
): Promise<Uint8Array | undefined> {
    const bytes = new Uint8Array(CLIENT_KEY_BYTES);
    crypto.getRandomValues(bytes);
    const candidate = bytes.toBase64({
        ...CLIENT_KEY_BASE64URL,
        omitPadding: true,
    });

    const first = await storage.keep(CLIENT_KEY_NAME, candidate);
    if (first.stood) {
        const standing = keyOf(first.value);
        if (standing !== undefined) {
            return standing;
        }
        await storage.set(CLIENT_KEY_NAME, candidate);
    }
    const second = await storage.keep(CLIENT_KEY_NAME, candidate);
    return second.stood ? keyOf(second.value) : undefined;
}

/**
 * The key of a document whose storage's node says what stands. The node's
 * answer decides wherever there is one, and the document's cookie text is not
 * read. Where the node gives no answer, nothing is made or set: a key the
 * cookie text shows is the key, and where it shows none this fails with what
 * the request failed with. So a browser that holds a key starts while the
 * node cannot be asked.
 */
async function keptKey(storage: KeepingStorage): Promise<Uint8Array> {
    let key: Uint8Array | undefined;
    try {
        key = await standingKey(storage);
    } catch (err) {
        if (!unanswered(err)) {
            throw err;
        }
        const shown = keyOf(await storage.get(CLIENT_KEY_NAME));
        if (shown === undefined) {
            throw err;
        }
        console.error("Failed to renew client key:", err);
        return shown;
    }
    if (key === undefined) {
        throw new Error(NOT_KEPT);
    }
    return key;
}

/**
 * Loads the client key from `storage`, generating one only when none exists,
 * and writes it back so backends whose entries expire renew it. A failed
 * renewal does not fail this call. A new key is stored before this call
 * resolves.
 *
 * Where the storage's node says what stands, the key is the one the node
 * says the browser holds, and this call fails where the browser keeps none.
 */
export async function loadClientKey(storage: DeviceStorage): Promise<void> {
    await navigator.locks.request(CLIENT_KEY_LOCK, async () => {
        if (keeps(storage)) {
            clientKey = await keptKey(storage);
            return;
        }

        const stored = await storage.get(CLIENT_KEY_NAME);
        if (stored !== undefined) {
            clientKey = Uint8Array.fromBase64(stored, CLIENT_KEY_BASE64URL);
            await storage.set(CLIENT_KEY_NAME, stored).catch((err) => {
                console.error("Failed to renew client key:", err);
            });
            return;
        }

        const bytes = new Uint8Array(CLIENT_KEY_BYTES);
        crypto.getRandomValues(bytes);
        clientKey = bytes;
        const key = bytes.toBase64({
            ...CLIENT_KEY_BASE64URL,
            omitPadding: true,
        });
        await storage.set(CLIENT_KEY_NAME, key);
    });
}

/**
 * The key the plugins seal and open this device's records with: the one the
 * start ended on, for the document's life.
 */
export function getClientKeyBytes(): Uint8Array {
    if (clientKey === undefined) {
        throw new Error("Client key is not loaded");
    }
    return clientKey;
}
