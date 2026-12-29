import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { type Who, throughHome } from "./asks";
// WHICH APP BILLS IS THE CHAIN'S WORD.
//
// The account's fuel is said by the app that bills, and which app that is differs from network to network: a
// network names one, or none (nobody bills there, and there is no fuel to show). So the dock holds no such name of
// its own. It reads the chain's: the transaction service's read `billingService`, asked through the dock's own
// host for the account that is signed in (asks.ts `throughHome`: there is no address to ask at for a visitor, and
// a visitor's dock shows no account line that would need one).
//
// THE COST: one request of the node in a load of the dock. While that request fails, one more at each event that
// opens the account's figures again (main.ts `openFigures`); never on a clock. The chain's word is kept for the
// load: a network that names another app while a dock is open is read at that dock's next load.

/** The service that answers for the chain itself. */
const CHAIN_APP = "transact";
/** The read, as the text of a query. */
const QUERY = "query { billingService }";
/** How long the node is given to answer. After that the read is not had by that asking. */
const BILLING_ASK_MS = 10_000;

/** The app the chain names as the one that bills; `null`: it names none, nobody bills. */
export type Billing = string | null;

/**
 * THE CHAIN'S ANSWER, READ STRICTLY. An app: `billingService` is an app's account name. `null`: the member is there,
 * it is `null`, and the answer carries no error: the chain names none. `undefined`: NOT READ, for everything else (an
 * answer with errors, no data, no such member, a value that is no app's name). "Nobody bills" is said only by an
 * answer that says it: a read that failed is never taken for it, since that would take the fuel off the bar of an
 * account that is billed.
 */
export const billingOf = (reply: unknown): Billing | undefined => {
    if (typeof reply !== "object" || reply === null) return undefined;
    const { data, errors } = reply as { data?: unknown; errors?: unknown };
    if (errors !== undefined && !(Array.isArray(errors) && errors.length === 0)) return undefined;
    if (typeof data !== "object" || data === null) return undefined;
    // (A member that is not there is `undefined`, which is no name: not read.)
    const named = (data as { billingService?: unknown }).billingService;
    if (named === null) return null;
    return typeof named === "string" && appNamePattern.test(named) ? named : undefined;
};

/**
 * THE REQUEST, for `who`: the node's own answer, never the browser's copy of an earlier one. `undefined` (not read)
 * for a visitor, who is asked for nothing, and wherever the node does not answer with the read: the request fails,
 * the node refuses it, or the answer is not the read's.
 */
export const askBilling =
    (fetcher: typeof fetch) =>
    async (who: Who): Promise<Billing | undefined> => {
        const at = throughHome(who, CHAIN_APP, "/graphql");
        if (!at) return undefined;
        try {
            const reply = await fetcher(at, { method: "POST", headers: { "Content-Type": "application/graphql" }, body: QUERY, cache: "no-store", signal: AbortSignal.timeout(BILLING_ASK_MS) });
            return reply.ok ? billingOf(await reply.json()) : undefined;
        } catch {
            return undefined;
        }
    };

/**
 * THE CHAIN'S WORD, KEPT FOR THE LOAD. `read` asks where it is not had; an answer (an app, or `null`) is kept and
 * not asked for again. A READ THAT FAILED KEEPS NOTHING: `app` stays `undefined`, and the next `read` asks again.
 * Two reads under way together wait for ONE request. Nothing here asks by itself.
 */
export const billing = (ask: () => Promise<Billing | undefined>) => {
    let app: Billing | undefined;
    let underWay: Promise<Billing | undefined> | undefined;
    return {
        /** The app that bills; `null`: nobody bills; `undefined`: not read (not asked yet, or the read failed). */
        get app(): Billing | undefined {
            return app;
        },
        read(): Promise<Billing | undefined> {
            if (app !== undefined) return Promise.resolve(app);
            underWay ??= Promise.resolve()
                .then(ask)
                .catch(() => undefined)
                .then((said) => {
                    underWay = undefined;
                    if (said !== undefined) app = said;
                    return said;
                });
            return underWay;
        },
    };
};

/**
 * WHAT THE ACCOUNT'S PANEL SAYS OF REMOVING A PUBLISHED KEY, by the chain's word (`said`, as `billing` holds it).
 * The removal is one transaction of the account's. THAT IT IS "PAID FROM YOUR FUEL" IS SAID ONLY WHERE THE CHAIN
 * NAMES AN APP THAT BILLS: where it names none there is no fuel, and where its word is not read the dock does not
 * know of any, so the sentence that could be untrue on the network it is read on is not said there.
 * - `account`: the account's own row holds another passkey's key;
 * - `app`: the row of the app named does;
 * - `removing`: while the removal is under way.
 */
export const keyWords = (said: Billing | undefined) => {
    const paid = typeof said === "string" ? ", paid from your fuel" : "";
    return {
        account: `The key published for your account was not made by the passkey on this device, so what people seal to you with it cannot be opened here. It may come from another passkey of yours. Press to remove it (one transaction of your account's${paid}): this device's key is then published with the next thing you do on this network. Devices that use the other passkey will then be the ones that cannot open what is new.`,
        app: (app: string) =>
            `The key published for you in ${app} was not made by the passkey on this device, so what people seal to you in ${app} cannot be opened here. It may come from another passkey of yours. Press to remove it (one transaction of your account's${paid}): ${app} then publishes this device's key with the next thing you do there. Devices that use the other passkey will then be the ones that cannot open what is new.`,
        removing: `Removing… One transaction of your account's${paid}.`,
    };
};
