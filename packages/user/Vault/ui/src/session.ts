// Unlocking, making and locking a vault: the steps shared by the vault's
// own page and its frame.
import { scryptAsync } from "@noble/hashes/scrypt";
import { bytesToHex, hexToBytes, utf8ToBytes } from "@noble/hashes/utils";

import { ERASABLE, IMPORTED, Keys, cleanPhrase } from "./core";
import { stateKey } from "./derive";
import * as store from "./store";

/** The host of the network: this page's host without its first label. */
export const rootHost = () => location.host.slice(location.host.indexOf(".") + 1);

let chain: Promise<Uint8Array> | undefined;
/** The network's id, asked of this host once. */
export const chainId = () =>
    (chain ??= fetch("/common/chainid")
        .then((r) => {
            if (!r.ok) throw new Error("The network could not be asked which it is.");
            return r.json();
        })
        .then((hex: string) => hexToBytes(hex.toLowerCase())));

export const idOf = async (account: string) => store.vaultId(bytesToHex(await chainId()), account);

export type State = "none" | "locked" | "unlocked";

export const stateOf = async (account: string): Promise<State> => {
    const id = await idOf(account);
    const record = await store.load(id);
    if (!record) return "none";
    return (await store.recall(id)) ? "unlocked" : "locked";
};

/** The account's keys, if its vault is unlocked in this browser. */
export const keysOf = async (account: string): Promise<Keys | undefined> => {
    const id = await idOf(account);
    const v = await store.recall(id);
    if (!v) return undefined;
    const scope = { chainId: await chainId(), account };
    return keysFrom(v, scope, await store.readContents(id, stateKey(v, scope)));
};

const keysFrom = (v: Uint8Array, scope: { chainId: Uint8Array; account: string }, contents: store.Contents) =>
    new Keys(
        v,
        scope,
        new Map(Object.entries(contents.imported)),
        new Map(Object.entries(contents.erasable ?? {}).map(([k, e]) => [k, hexToBytes(e)])),
    );

/**
 * Makes one of a service's erasable sub-seeds: 32 random bytes, kept in
 * the vault's state. From then on they are something that must not be lost
 * while the keys under them are needed. The vault must be unlocked.
 */
export const createErasable = async (account: string, service: string, name: string) => {
    if (!name.startsWith(ERASABLE) || name.length > 32) throw new Error("That is not a name for an erasable sub-seed.");
    const id = await idOf(account);
    const v = await store.recall(id);
    if (!v) throw new Error("the vault is locked");
    try {
        const key = stateKey(v, { chainId: await chainId(), account });
        const contents = await store.readContents(id, key);
        const at = `${service}\n${name}`;
        contents.erasable ??= {};
        if (contents.erasable[at]) throw new Error("That sub-seed exists already.");
        contents.erasable[at] = bytesToHex(crypto.getRandomValues(new Uint8Array(32)));
        await store.writeContents(id, key, contents);
    } finally {
        v.fill(0);
    }
};

/**
 * Destroys one of a service's erasable sub-seeds, after the passkey: its
 * bytes are deleted from the vault's state, and with them every key under
 * it. This reaches the vault as it is kept here; a backup file saved
 * earlier still holds them.
 */
export const destroyErasable = async (account: string, service: string, name: string) => {
    const v = await secretByPasskey(account);
    try {
        const id = await idOf(account);
        const key = stateKey(v, { chainId: await chainId(), account });
        const contents = await store.readContents(id, key);
        const at = `${service}\n${name}`;
        if (!contents.erasable?.[at]) throw new Error("That sub-seed is already gone.");
        delete contents.erasable[at];
        await store.writeContents(id, key, contents);
    } finally {
        v.fill(0);
    }
};

export const lockVault = async (account: string) => store.lock(await idOf(account));

/** Thrown where the account's passkey has to be used first. */
export class NeedsPasskey extends Error {
    constructor() {
        super("Your passkey is needed for this.");
    }
}

/**
 * Opens the account's vault with a wrap key (gofractally/psibase#2334,
 * sections 2 and 8). The key is made from the account's passkey where the
 * passkey is used, which is on this origin (passkey/); it is never on any
 * other.
 *
 * - No vault yet: one is made, with a new secret (or the one just read
 *   from a backup file), wrapped under this key.
 * - A vault: it is unlocked if the key opens one of its wrappers. If it
 *   opens none the vault is left exactly as it is: it is never replaced
 *   because it would not open.
 *
 * `fresh`: the passkey was used just now for the vault's own page, which
 * may then do the one thing it asked for.
 */
export const openWith = async (
    account: string,
    key: Uint8Array,
    credentialId: Uint8Array,
    fresh: boolean,
    /**
     * The passkey was just made for an account that does not exist yet
     * (store.ts `provisional`). Otherwise the account exists and the
     * passkey is known to be its own.
     */
    forNewAccount = false,
    /**
     * Whether a vault a sign-up left here may be started again. Not where
     * the account may have come to exist since (passkey/page.ts `create`).
     */
    startAgain = forNewAccount,
): Promise<"created" | "restored" | "unlocked"> => {
    const id = await idOf(account);
    let record = await store.load(id);
    // A vault left by a sign-up that was given up holds nothing and was
    // wrapped for a passkey that is gone: a new sign-up starts it again.
    if (record?.provisional && forNewAccount && startAgain) record = undefined;
    let outcome: "created" | "restored" | "unlocked" = "unlocked";
    let v: Uint8Array | undefined;
    if (!record) {
        const restoring = forNewAccount ? undefined : await store.takeRestore(id);
        v = restoring?.v ?? crypto.getRandomValues(new Uint8Array(32));
        await store.create(id, await store.wrap(id, key, credentialId, v), restoring?.state, forNewAccount);
        outcome = restoring ? "restored" : "created";
    } else {
        for (const wrapper of record.wrappers) {
            try {
                v = await store.unwrap(id, key, wrapper);
                break;
            } catch {
                // Not this wrapper's key.
            }
        }
        if (!v) {
            // The account's passkey was replaced (it was recovered with a
            // new one). If the vault is unlocked here, V is at hand: it is
            // wrapped for the new passkey too, checked to open with it,
            // and from now on the new passkey opens the vault (section
            // 10). If the vault is locked, nothing here can read V, and
            // the vault is left exactly as it is: it comes back from its
            // backup file.
            const open = await store.recall(id);
            if (!open) throw new Error("wrong-passkey");
            const added = await store.wrap(id, key, credentialId, open);
            const again = await store.unwrap(id, key, added);
            if (again.length !== open.length || again.some((b, i) => b !== open[i])) throw new Error("wrong-passkey");
            again.fill(0);
            await store.addWrapper(id, added);
            v = open;
        }
    }
    if (!forNewAccount) await store.confirm(id);
    await store.remember(id, v);
    v.fill(0);
    if (fresh) await store.markProved(id);
    return outcome;
};

/** Whether the passkey was used just now for the vault's page. */
export const isProved = async (account: string) => store.isProved(await idOf(account));

/** V, for one action that the passkey was just used for. */
const secretByPasskey = async (account: string): Promise<Uint8Array> => {
    const id = await idOf(account);
    if (!(await store.takeProved(id))) throw new NeedsPasskey();
    const v = await store.recall(id);
    if (!v) throw new NeedsPasskey();
    return v;
};

/** The 24 words of one of a service's hierarchies, after the passkey. */
export const phraseByPasskey = async (account: string, service: string, seed: string) => {
    const v = await secretByPasskey(account);
    try {
        const scope = { chainId: await chainId(), account };
        const contents = await store.readContents(await idOf(account), stateKey(v, scope));
        return keysFrom(v, scope, contents).phrase(service, seed);
    } finally {
        v.fill(0);
    }
};

/**
 * Takes a BIP39 phrase in as one of a service's hierarchies, under a name
 * of the imported kind, after the passkey. A name is used once: an import
 * never replaces a phrase, and never changes a key the service already has.
 */
export const importPhrase = async (account: string, service: string, name: string, text: string) => {
    const phrase = cleanPhrase(text);
    if (!phrase) throw new Error("That is not a recovery phrase: check each word and their order.");
    if (!name.startsWith(IMPORTED) || name.length > 32) throw new Error("That is not a name for an imported phrase.");
    const v = await secretByPasskey(account);
    try {
        const id = await idOf(account);
        const key = stateKey(v, { chainId: await chainId(), account });
        const contents = await store.readContents(id, key);
        const at = `${service}\n${name}`;
        if (contents.imported[at]) throw new Error("A phrase was already brought in under that name.");
        if (Object.entries(contents.imported).some(([k, p]) => k.startsWith(`${service}\n`) && p === phrase))
            throw new Error("That phrase was brought in before.");
        contents.imported[at] = phrase;
        await store.writeContents(id, key, contents);
        // Usable at once, as after any passkey prompt.
        await store.remember(id, v);
    } finally {
        v.fill(0);
    }
};

// ------------------------------------------------------------ backup file
//
// The whole vault, for the user to keep wherever they like (section 9): V
// under a key made from a password. It restores the vault with no passkey,
// so it is as strong as its password.
//
// The key is made with scrypt (N = 2^17, r = 8, p = 1: about 128 MB and a
// second or two). The specification names Argon2id, with its parameters
// still open; the file says which function and parameters made it, so
// another can be added without breaking this one.

const BACKUP_KIND = "psibase-vault-backup";
const SCRYPT = { N: 2 ** 17, r: 8, p: 1 };
export const MIN_PASSWORD = 12;

interface BackupFile {
    kind: typeof BACKUP_KIND;
    version: 1;
    chainId: string;
    account: string;
    kdf: { name: "scrypt"; N: number; r: number; p: number; salt: string };
    nonce: string;
    data: string;
    /** The vault's encrypted state, as it is kept: its key comes from V. */
    state?: { nonce: string; data: string };
}

const backupAad = (file: Pick<BackupFile, "chainId" | "account">) =>
    utf8ToBytes(`${BACKUP_KIND}/1\n${file.chainId}:${file.account}`);

const passwordKey = async (password: string, kdf: BackupFile["kdf"], usage: KeyUsage) => {
    if (kdf.name !== "scrypt" || kdf.N > 2 ** 20 || kdf.r > 16 || kdf.p > 4)
        throw new Error("This backup was made in a way this version cannot read.");
    const raw = await scryptAsync(utf8ToBytes(password.normalize("NFKC")), hexToBytes(kdf.salt), {
        N: kdf.N,
        r: kdf.r,
        p: kdf.p,
        dkLen: 32,
    });
    return crypto.subtle.importKey("raw", raw as BufferSource, "AES-GCM", false, [usage]);
};

/** The text of a backup file for the account's vault, after the passkey. */
export const backupFile = async (account: string, password: string): Promise<string> => {
    if (password.length < MIN_PASSWORD)
        throw new Error(`A backup's password is at least ${MIN_PASSWORD} characters.`);
    const v = await secretByPasskey(account);
    try {
        const head = { chainId: bytesToHex(await chainId()), account };
        const kdf = { name: "scrypt" as const, ...SCRYPT, salt: bytesToHex(crypto.getRandomValues(new Uint8Array(16))) };
        const nonce = crypto.getRandomValues(new Uint8Array(12));
        const data = await crypto.subtle.encrypt(
            { name: "AES-GCM", iv: nonce, additionalData: backupAad(head) as BufferSource },
            await passwordKey(password, kdf, "encrypt"),
            v as BufferSource,
        );
        const file: BackupFile = {
            kind: BACKUP_KIND,
            version: 1,
            ...head,
            kdf,
            nonce: bytesToHex(nonce),
            data: bytesToHex(new Uint8Array(data)),
        };
        const kept = (await store.load(await idOf(account)))?.state;
        if (kept) file.state = { nonce: bytesToHex(kept.nonce), data: bytesToHex(kept.data) };
        return JSON.stringify(file, null, 2) + "\n";
    } finally {
        v.fill(0);
    }
};

/**
 * Reads a vault from a backup file and holds it until the account's
 * passkey is used: it is then wrapped under that passkey (`openWith`), with
 * the same secret and so the same keys. Only where the account has no
 * vault: one that exists is never replaced.
 */
export const restoreVault = async (account: string, text: string, password: string) => {
    const id = await idOf(account);
    if (await store.load(id)) throw new Error("This account already has a vault in this browser.");
    let file: BackupFile;
    try {
        file = JSON.parse(text);
    } catch {
        throw new Error("That is not a vault backup file.");
    }
    if (file?.kind !== BACKUP_KIND || file.version !== 1) throw new Error("That is not a vault backup file.");
    const here = bytesToHex(await chainId());
    if (file.chainId !== here) throw new Error("That backup is of a vault on another network.");
    if (file.account !== account) throw new Error(`That backup is of ${file.account}'s vault, not ${account}'s.`);
    let v: Uint8Array;
    try {
        v = new Uint8Array(
            await crypto.subtle.decrypt(
                { name: "AES-GCM", iv: hexToBytes(file.nonce) as BufferSource, additionalData: backupAad(file) as BufferSource },
                await passwordKey(password, file.kdf, "decrypt"),
                hexToBytes(file.data) as BufferSource,
            ),
        );
    } catch {
        throw new Error("The password does not open that backup.");
    }
    if (v.length !== 32) throw new Error("That backup is damaged.");
    await store.holdRestore(
        id,
        v,
        file.state && { nonce: hexToBytes(file.state.nonce), data: hexToBytes(file.state.data) },
    );
    v.fill(0);
};

/** A request, made through Supervisor, to show one of a service's phrases or to take one in. */
export const ticketFor = async (kind: "export" | "import" | "destroy", account: string, service: string, seed: string) =>
    store.putTicket({ kind, vault: await idOf(account), account, service, seed });
