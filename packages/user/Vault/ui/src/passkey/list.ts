// The list of a passkey's accounts, sealed and opened (gofractally/
// psibase#2275, section 4.2). The node keeps it as one opaque blob:
//
//   locator = H(5, root)[0..32]     where it is stored; only the passkey holder can compute it
//   key     = H(6, root)[0..32]     AES-256-GCM key; never leaves the vault's origin
//   blob    = nonce[12] || AES-GCM(key, nonce, plaintext[4068])      always 4096 bytes
//   plaintext = u32le(length) || utf8(JSON) || zero padding
//
// The fixed size hides how many accounts there are. Supervisor's sign-in
// page fetches and stores the blob; it is sealed and opened here, because
// the key comes from the root.
import type { ListedAccount } from "./wire";

const BLOB_SIZE = 4096;
const NONCE_SIZE = 12;
const TAG_SIZE = 16;
const PLAIN_SIZE = BLOB_SIZE - NONCE_SIZE - TAG_SIZE;

const aesKey = (key: Uint8Array, usage: KeyUsage) =>
    crypto.subtle.importKey("raw", key as BufferSource, "AES-GCM", false, [usage]);

export const sealList = async (
    key: Uint8Array,
    accounts: ListedAccount[],
): Promise<Uint8Array> => {
    const json = new TextEncoder().encode(JSON.stringify({ v: 1, accounts }));
    if (json.length > PLAIN_SIZE - 4) {
        throw new Error("This passkey holds too many accounts to list.");
    }
    const plain = new Uint8Array(PLAIN_SIZE);
    new DataView(plain.buffer).setUint32(0, json.length, true);
    plain.set(json, 4);
    const nonce = crypto.getRandomValues(new Uint8Array(NONCE_SIZE));
    const sealed = new Uint8Array(
        await crypto.subtle.encrypt(
            { name: "AES-GCM", iv: nonce },
            await aesKey(key, "encrypt"),
            plain,
        ),
    );
    const blob = new Uint8Array(BLOB_SIZE);
    blob.set(nonce, 0);
    blob.set(sealed, NONCE_SIZE);
    return blob;
};

export const openList = async (
    key: Uint8Array,
    blob: Uint8Array,
): Promise<ListedAccount[]> => {
    if (blob.length !== BLOB_SIZE) throw new Error("Unexpected account list size");
    const plain = new Uint8Array(
        await crypto.subtle.decrypt(
            { name: "AES-GCM", iv: blob.slice(0, NONCE_SIZE) as BufferSource },
            await aesKey(key, "decrypt"),
            blob.slice(NONCE_SIZE) as BufferSource,
        ),
    );
    const length = new DataView(plain.buffer).getUint32(0, true);
    if (length > PLAIN_SIZE - 4) throw new Error("Unexpected account list");
    const parsed = JSON.parse(
        new TextDecoder().decode(plain.subarray(4, 4 + length)),
    ) as { accounts?: ListedAccount[] };
    return (parsed.accounts ?? []).filter(
        (a) =>
            typeof a?.name === "string" &&
            /^\d+$/.test(a.ownerSeq) &&
            /^\d+$/.test(a.activeSeq),
    );
};
