// The grant for an app's pages, made and sealed (gofractally/psibase#2334,
// "keys in each app's partition": section 2c).
//
// Made by a page of the vault that is opened as a page, in the vault's own
// storage, and by nothing else: the vault's page on the way into an app
// (page.ts), and the passkey page where a new account's passkey is made on
// the way into an app (passkey/page.ts), which saves the visitor the second
// visit. Each decides for itself whether a grant may be made; this is only
// the making.
import { bytesToHex } from "@noble/hashes/utils";

import { serviceSecret, stateKey } from "../derive";
import { signingKeyForGrant } from "../keystore";
import { chainId, idOf, portableForDockGrant, settingsKeyOf } from "../session";
import * as store from "../store";
import { put } from "../transit";
import { DOCK_APP } from "./dock";
import { epochs, presentEpoch } from "./epoch";
import { MAX_SEALED_TEXT, encodeGrant } from "./grant";
import { type Request, type Sealed, sealFor } from "./transport";

/** This browser's vault's record of an app's partition for an account: its secret, and the epoch the app was last given the account at (none: not given since that was kept). */
type Partition = { id: string; secret: Uint8Array; epoch?: number };

/**
 * The grant of `account`'s keys for `app`'s pages, sealed to the frame that
 * asked (`request`); the sealed one-time key is left with the node for that
 * frame. `v`: the account's vault, unlocked (the caller wipes it). Returns
 * the sealed grant's text, for an address fragment.
 */
export const grantFor = async (v: Uint8Array, request: Request, account: string, app: string): Promise<string> => {
    const sealed = await sealedGrantFor(v, request, account, app);
    // The sealed one-time key, left with the node for the frame: it is
    // sent before the visitor is, so it is there when the frame asks.
    await put("key", sealed.key);
    return sealed.message;
};

/**
 * The same grant, sealed, with nothing left anywhere: both halves are the
 * caller's to hand over (passkey/page.ts leaves them together, for the app,
 * once the account exists: transit.ts `keys`).
 */
export const sealedGrantFor = async (v: Uint8Array, request: Request, account: string, app: string): Promise<Sealed> => {
    const chain = await chainId();
    const chainHex = bytesToHex(chain);
    const scope = { chainId: chain, account };
    // THE KEY, ONLY IF IT STANDS NOW, with the epochs read at this line (keystore.ts `signingKeyForGrant`): whoever
    // calls this decided a while ago that a grant may be made, and may have shown a question since. An account that
    // was signed out of this browser meanwhile has no key here that is handed on: its passkey is the way.
    const kept = await signingKeyForGrant(account, epochs());
    if (!kept) throw new Error(`This browser's vault has no signing key for ${account} that stands.`);
    const signingKey = kept.key;
    const vs = serviceSecret(v, scope, app);
    const partitionId = `partition:${chainHex}:${account}:${app}`;
    // The partition secret: the same for as long as this browser's vault
    // knows the app's partition, so that what the frame there asks of this
    // page later can be told from a forgery.
    const partition =
        (await store.getRecord<Partition>(partitionId)) ?? ({ id: partitionId, secret: crypto.getRandomValues(new Uint8Array(32)) } as Partition);
    await store.putRecord(partition);
    // THE EPOCH THE GRANT IS MADE AT IS THE ONE ITS KEY WAS KEPT AT (and, once it is made, the one its record says:
    // below), not the account's epoch as it reads further down: where the account is signed out between the look
    // above and the seal below, the grant is behind as it is made, and the frame it is for drops it (kept.ts).
    const epoch = kept.keptAt;
    // (The epoch is in a cookie, which the vault's own page renews when it hands keys on: epoch.ts `presentEpoch`.)
    presentEpoch(account);
    const contents = await store.readContents(await idOf(account), stateKey(v, scope));
    const own = <T>(all: Record<string, T> | undefined): [string, T][] =>
        Object.entries(all ?? {})
            .filter(([k]) => k.startsWith(`${app}\n`))
            .map(([k, value]) => [k.slice(app.length + 1), value]);
    const hex = (s: string) => Uint8Array.from(s.match(/../g) ?? [], (b) => parseInt(b, 16));
    // P, in the dock's grant and no other (grant.ts, version 2). Where P is not in this vault yet: none, and the
    // dock's grant is then as any app's.
    const portable = app === DOCK_APP ? await portableForDockGrant(account, v) : undefined;
    const plain = encodeGrant({
        chainId: chain,
        account,
        app,
        epoch,
        time: Math.floor(Date.now() / 1000),
        partitionSecret: partition.secret,
        signingKey,
        serviceSecret: vs,
        // From P, the vault secret from the passkey (session.ts `settingsKeyOf`). Where P is not in this vault yet
        // (its V is from before 2026-12-10 and the passkey has not been used here since): none, written as 32
        // zero bytes, which the frame there answers as "use the passkey once" (keystore.ts).
        settingsKey: (await settingsKeyOf(account, app, v)) ?? new Uint8Array(32),
        ...(portable ? { portable } : {}),
        imported: Object.fromEntries(own(contents.imported)),
        erasable: Object.fromEntries(own(contents.erasable).map(([k, e]) => [k, hex(e)])),
    });
    try {
        const sealed = await sealFor(request, "grant", app, plain);
        if (sealed.message.length > MAX_SEALED_TEXT) throw new Error("What this app keeps in the vault is more than can be handed to its pages at once.");
        // THE APP WAS GIVEN THE ACCOUNT, AT THIS EPOCH: said by the partition's record from here on, and not before
        // the grant is made (one that could not be made leaves the record as it was). enter/again.ts reads it.
        await store.putRecord({ ...partition, epoch });
        return sealed;
    } finally {
        plain.fill(0);
        portable?.fill(0);
        signingKey.secret.fill(0);
        vs.fill(0);
    }
};
