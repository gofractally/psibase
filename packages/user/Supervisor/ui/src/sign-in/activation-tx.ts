// THE FIRST TRANSACTION OF AN ACCOUNT THAT NO KEY RECORD NAMES YET: ONE TRANSACTION OF THREE ACTIONS, all sent by the
// account, signed with the owner key its passkey makes. That key signs in the vault (./passkey.ts `accountKeys`).
//
//   1. the action of the app that made the account: its service, its method and its arguments AS THEY ARE HANDED
//      IN. Nothing of the arguments is read or packed here.
//   2. the auth service's `setKeys`: the owner key and the key the account's devices sign with, each with the
//      sequence the vault made it with, and no recovery partner.
//   3. the accounts service's `setAuthServ`: that auth service becomes the account's. (After 2: the accounts service
//      takes an auth service only where that service says it can speak for the account, and this one says so once
//      `setKeys` ran.)
//
// THE CLAIM IS THE OWNER KEY'S, AND ITS CHECKER IS NOT FROM A RECORD: no auth service has stored this key, so no
// record holds a checker beside it. The claim names the code that the default checker account of the key's type
// holds now, by that code's hash, whole. That is the vault page's own rule for such a key, with its own reading of
// the host's list (Vault passkey/signing.ts `claimChecker`, `askCheckers`, `ACCOUNT_KEY`): called here, and written
// nowhere a second time. The list is read once for the transaction, when everything else is in hand, and is not
// read anew for a second signing.
//
// WHO PACKS WHAT. The app's arguments come packed. `setKeys`' arguments are packed by the auth service from their
// JSON (its `/pack_action/setKeys`), as those of every action of that service a sign-in page sends.
// `setAuthServ`'s one argument, an account's number, is packed here by the format library's record, as the host's
// own sender packs its arguments (../host/publish-roots.ts): the page asks as a guest, and a guest is answered
// `/pack_action` at the auth service and at no other (HttpServer `guestMayRequest`). The head, the header, the
// signature, the push and the one signing anew are the pages' one loop (./owner-tx.ts `pushClaimedToBlock`).
// (The vault page's module brings that page's key derivation with it, account-keys.ts, of which it uses the number
// of an account's name alone: no function that derives anything is called from here. psio is the format library.)
import * as psio from "../../../../../../external/psio/js/src/index";
import { ACCOUNT_KEY, askCheckers, claimChecker } from "../../../../Vault/ui/src/passkey/signing";
import { actionMethod } from "../method-number";
import type { Network } from "./device";
import { keySpecJson } from "./key-format";
import { AUTH_SERVICE, keyNotRead, numberOf, postForBytes, pushClaimedToBlock, wholeBytes } from "./owner-tx";
import type { AccountKeys } from "./passkey";

/** The service that holds which auth service an account has. */
const ACCOUNTS = "accounts";
const SET_KEYS = "setKeys";
const SET_AUTH_SERVICE = "setAuthServ";

/** `accounts::setAuthServ`'s argument, as the service reads it. */
const SetAuthServiceArgs = psio.record(SET_AUTH_SERVICE, { authService: psio.u64 });

/** What the account's first transaction carries: the account, and the one action of the app that made it. */
export interface Activation {
    /** The account: the sender of all three actions. */
    name: string;
    /** The app's service. */
    app: string;
    /** The action of that service, by its name. */
    method: string;
    /** The action's arguments, packed: carried as they are. */
    data: Uint8Array;
}

/**
 * Sends the account's first transaction and returns once it is in a block. Throws as the loop does (./owner-tx.ts
 * `pushClaimedToBlock`): `NotKnown` where it is not known what became of the transaction.
 *
 * BEFORE THE NODE IS ASKED ANYTHING: both keys are whole bytes in hex (else the sentence for a key that could not be
 * read), and the account, the app and the method are numbered (a name that is no account's, a method that is none:
 * the codecs' words). THEN, in this order: the auth service packs `setKeys`; the host's list of checkers is read (a
 * list with no entry for the key's type: the library's sentence, and nothing is signed); the loop reads the head,
 * has the owner key sign and pushes. `keys.signAsOwner` asks nobody anything.
 */
export const pushActivation = async (net: Network, what: Activation, keys: AccountKeys): Promise<void> => {
    const owner = wholeBytes(keys.owner.key);
    if (owner === undefined || wholeBytes(keys.active.key) === undefined) throw new Error(keyNotRead(what.name));
    // The numbers the chain reads, all of them before the node is asked anything.
    const sender = numberOf(what.name);
    const authService = numberOf(AUTH_SERVICE);
    const ofTheApp = { sender, service: numberOf(what.app), method: actionMethod(what.method), rawData: what.data };
    const setKeys = { sender, service: authService, method: actionMethod(SET_KEYS) };
    const setAuthService = { sender, service: numberOf(ACCOUNTS), method: actionMethod(SET_AUTH_SERVICE), rawData: SetAuthServiceArgs.encodeChecked({ authService }) };
    const keysPacked = await postForBytes(
        `${net.siblingOrigin(AUTH_SERVICE)}/pack_action/${SET_KEYS}`,
        { owner: keySpecJson(keys.owner), active: keySpecJson(keys.active) },
        net.token,
    );
    const verifier = claimChecker(await askCheckers(), ACCOUNT_KEY);
    await pushClaimedToBlock(net, what.name, { verifier, rawData: owner }, [ofTheApp, { ...setKeys, rawData: keysPacked }, setAuthService], (digest) => keys.signAsOwner(digest));
};
