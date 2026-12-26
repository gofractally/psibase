// THE ADMIN'S TOUCH WHERE A PAGE SENDS IT ITSELF, for a signature by the
// vault's key for the producer's account: a transaction sent as that
// account (open-signup.ts, `asProducer`) and the hand-over's begin
// (components/take-producer-account.tsx, pages/handover-page.tsx). The
// touch is THIS NODE'S (vault-touch.ts): an admin's passkey touched, or the
// admin's secret key asked for in its box (gofractally/psibase#3019), ONCE
// FOR EACH SIGNATURE and kept for none. Here is what the page says as a
// send begins, what the request carries of the touch, and how what the
// node refuses after it is said.
//
// Nothing here reads `window` or the page's wasm
// (test/producer-touch.test.mjs gives its own vault).
import { keyWords } from "./admin-login.ts";
import type { Touched, VaultTouch } from "./vault-touch.ts";

/** This node's touch as a sender needs it: a page has it from `useVaultTouch()`. */
export type AdminTouch = Pick<VaultTouch, "byKey" | "touch">;

/** What a touch is taken with: `vaultAdmin()`. */
type Vault = Parameters<VaultTouch["touch"]>[0];

/**
 * What the page says as a send as the producer's account begins: what is
 * being done and, where the node asks for a touch, what the person is
 * asked for. (A test node asks for none.)
 */
export const signingWords = (
    what: string,
    how: { producer: string; admin: Pick<AdminTouch, "byKey">; development: boolean },
): string =>
    how.development
        ? `${what}.`
        : how.admin.byKey
          ? `${what}: give your secret key to sign as ${how.producer}.`
          : `${what}: touch your passkey to sign as ${how.producer}.`;

/**
 * What the request for ONE signature carries of the admin: one touch,
 * taken now (the person is asked at each call, and nothing of an answer is
 * kept); nothing on a test node, whose vault asks for none.
 */
export const signingTouch = async (
    how: { admin: Pick<AdminTouch, "touch">; development: boolean },
    vault: Vault,
): Promise<{ touch?: Touched }> => (how.development ? {} : { touch: await how.admin.touch(vault) });

/**
 * What the node refused after the touch, as the page says it. The vault
 * cannot tell a key from a passkey, so its own refusals name a passkey
 * (`keyWords`, admin-login.ts): where the admin's way in is a secret key,
 * those are said of the key. `said`: the node's words, or an answer's body
 * that holds them (`{"error": …}`, as common-lib's `postJson` hands it on).
 * Anything else, and everything on a node whose admin is a passkey, is as
 * it was said.
 */
export const refusedWords = (admin: Pick<AdminTouch, "byKey">, said: string): string => {
    if (!admin.byKey) return said;
    let sentence = said;
    try {
        const body: unknown = JSON.parse(said);
        const error = typeof body === "object" && body !== null ? (body as Record<string, unknown>).error : undefined;
        if (typeof error === "string") sentence = error;
    } catch {
        // (Words, not a body.)
    }
    const ofKey = keyWords(sentence);
    return ofKey === sentence ? said : ofKey;
};

/** What was thrown for such a refusal, said so: the same error where its words stay as they are. */
export const refusedError = (admin: Pick<AdminTouch, "byKey">, e: unknown): unknown => {
    if (!(e instanceof Error)) return e;
    const words = refusedWords(admin, e.message);
    return words === e.message ? e : new Error(words);
};
