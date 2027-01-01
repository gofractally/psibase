// HOW AN ACCOUNT SIGNS, read from the chain now, with nothing a plugin said: the accounts service names the
// account's auth service, and for an account that signs with a key its own record (the Vault page's auth-record.ts)
// holds the key its devices sign with and, beside it, the hash of the code that checks it.
//
// It decides who makes a client plugin's transaction (supervisor.ts `hostSubmit`): the host itself, for an account
// that signs with ONE key its record holds or with none; for an account that signs any other way, the account's
// own auth service's plugin, as before.
import { AUTH_SERVICE, type RecordKey, recordOf, recordRequest } from "../../../../Vault/ui/src/auth-record";
import { storedChecker } from "../stored-checker";
import type { Signer } from "./host-makes";
import type { Ask, AskPrepared } from "./key-ids";

/** The auth service whose accounts sign with no key. */
const NO_KEY_SERVICE = "auth-any";

export type HowSigned = Signer | { is: "other"; /** The account's auth service. */ service: string };

const unread = (what: string) => new Error(`host: ${what} could not be read from the chain: nothing was signed`);

/** Throws, in words for the person, where the chain did not say. */
export const readSigner = async (user: string, ask: Ask, askPrepared: AskPrepared): Promise<HowSigned> => {
    let service: unknown;
    try {
        const said = await ask("accounts", `query { getAccount(accountName: ${JSON.stringify(user)}) { authService } }`);
        service = said === undefined ? undefined : (JSON.parse(said) as { data?: { getAccount?: { authService?: unknown } | null } }).data?.getAccount?.authService;
    } catch {
        service = undefined;
    }
    if (typeof service !== "string" || !service) throw unread(`how ${user} signs`);
    if (service === NO_KEY_SERVICE) return { is: "none" };
    if (service !== AUTH_SERVICE) return { is: "other", service };
    let active: RecordKey | undefined;
    try {
        const answer = await askPrepared(AUTH_SERVICE, recordRequest(user));
        active = answer === undefined ? undefined : recordOf(answer)?.active;
    } catch {
        active = undefined;
    }
    const verifier = active && storedChecker(active.checker);
    if (!active || !verifier) throw unread(`${user}'s key`);
    return { is: "key", key: active.key, verifier };
};
