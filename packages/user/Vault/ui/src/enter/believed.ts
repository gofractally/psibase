// WHETHER A STATEMENT IS BELIEVED (statement.ts), for the two frames of the
// vault that may be handed one under an app's pages: the frame in the app's
// entering page (enter/frame.ts), and the signing frame beside Supervisor's
// (keystore.ts `ks/entered`), which Supervisor's switching page reaches
// when an app is switched in a window of its own (gofractally/psibase#2390).
// One function, so that both check the same things. `epochs`: the accounts'
// present epochs, read by a page (enter/epoch.ts; a worker cannot).
import { take } from "../transit";
import type { Epochs } from "./kept";
import type { Pending } from "./request";
import { AHEAD_S, GOOD_FOR_S, decodeStatement, digestOf, transitOf } from "./statement";

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
/**
 * This network's chain id, hex; nothing if it could not be asked. ASKED OF THE NODE ITSELF, never out of the
 * browser's cache (`no-store`: ../session.ts `chainId` says why). The one question of the vault's frames in an
 * app's entering page (enter/frame.ts asks by it too).
 */
export const chainHex = async (): Promise<string | undefined> => {
    const chain = await fetch("/common/chainid", { cache: "no-store" }).then((r) => (r.ok ? r.json() : undefined));
    return typeof chain === "string" ? chain.toLowerCase() : undefined;
};

/**
 * A STATEMENT, in place of a sealed grant: the app is entered as an account
 * whose grant is here (statement.ts). Believed only if every one of these
 * holds, and then that grant is noted as the one placed last:
 * - it answers the pending request of THIS partition (its nonce), which the
 *   caller drops whatever comes of this: one use;
 * - it is for the app whose page holds this frame, on this network, and was
 *   signed within the last few minutes;
 * - it is the LAST answer that was made for this browser: its hash is what
 *   the node gives up for the vault's host, once (a statement from an
 *   earlier round with the same request, held back by the page, is not);
 * - a grant for the account it names is kept here for this app and still
 *   stands, and the signature is by that grant's own signing key (kept.ts).
 * The page that hands it over is not believed in anything: it cannot make
 * one (it has no key), change one (the account is inside what is signed),
 * or use one twice.
 */
export const believed = async (app: string, pending: Pending, value: string, epochs: Epochs): Promise<boolean> => {
    const statement = decodeStatement(value);
    if (!statement) return false;
    const { stated, signed, signature } = statement;
    if (stated.nonce.length !== pending.nonce.length || !stated.nonce.every((b, i) => b === pending.nonce[i])) return false;
    if (stated.app !== app) return false;
    const now = Math.floor(Date.now() / 1000);
    if (stated.time > now + AHEAD_S || stated.time < now - GOOD_FOR_S) return false;
    if ((await take("key")) !== (await transitOf(value))) return false;
    const chain = await chainHex();
    if (!chain || chain !== hex(stated.chainId)) return false;
    return (await import("./kept")).enteredAs(chain, stated.account, app, epochs, await digestOf(signed), signature);
};
