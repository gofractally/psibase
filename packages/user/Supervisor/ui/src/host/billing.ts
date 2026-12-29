// WHO BILLS: the app that sells fuel on this network, AS THE CHAIN SAYS IT.
//
// Nothing in this package names a billing service. The one that knows is `transact`: its read `billingService`
// answers the account the network's billing is set to, or none. Whatever here speaks of a refill (the broker's fuel
// app, the pinned shape of a fuel prefix in ./consent.ts, the plugin that is loaded to build one) takes the account
// from that answer and from nowhere else.
//
// THREE ANSWERS, and they are never folded into two:
//   an app's name   it bills: a refill is that app's, and no other app's;
//   null            the chain says NOBODY bills: nothing is named, nothing leads a transaction;
//   undefined       NO ANSWER (the node was not reached, refused, answered an error or another shape, or named
//                   what is no app). It is not "nobody": who asked goes on WITHOUT a refill this once and asks
//                   again the next time it needs to know.
//
// WHO ASKS. Each place that checks a transaction (./consent.ts: the host, the frame that signs, the key store's
// side) reads the answer ITSELF, with its own request: the place that hands a transaction on is the party under
// check, so its word for who bills is not taken. The cost is one request more in each place, made only when a
// transaction comes with a fuel prefix, and kept for the place's life once it is an answer (`whoBillsKept`).
//
// HOW IT IS ASKED: as GraphQL text, of `transact`. The asker's own door does the rest: the host compiles the text
// against the schema the service publishes and posts it to the service's `/pql`; a place with no compiler posts the
// text to the service's `/graphql`, where the node compiles it for a service that publishes a schema.
import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";

/** The service that knows who bills. */
export const WHO_BILLS_SERVICE = "transact";
/** Its one read: the account the network's billing is set to; none where nobody bills. */
export const WHO_BILLS_QUERY = "query { billingService }";

/** An app's name: it bills. null: the chain says nobody bills. undefined: NO ANSWER, which is never taken for nobody. */
export type WhoBills = string | null | undefined;

/** An account's name in the form an app has (./consent.ts `isApp`, the broker's `valid_app`): what may be named as the one that bills. */
const isApp = (name: unknown): name is string => typeof name === "string" && appNamePattern.test(name) && !name.startsWith("x-");

/**
 * Who bills, read now. `ask` posts one GraphQL query to a service and answers the body's text; rejecting, or
 * answering undefined, where the node did not answer. Never throws: what is not an answer is NO ANSWER.
 */
export const readWhoBills = async (ask: (service: string, query: string) => Promise<string | undefined>): Promise<WhoBills> => {
    try {
        const text = await ask(WHO_BILLS_SERVICE, WHO_BILLS_QUERY);
        if (typeof text !== "string") return undefined;
        const parsed: unknown = JSON.parse(text);
        if (!parsed || typeof parsed !== "object") return undefined;
        const { data, errors } = parsed as { data?: unknown; errors?: unknown };
        // (An answer that carries an error says nothing of who bills, whatever stands beside it.)
        if (Array.isArray(errors) ? errors.length > 0 : errors !== undefined && errors !== null) return undefined;
        // (The member must BE there: an answer without it is a service that does not know the question, not a network nobody bills on.)
        if (!data || typeof data !== "object" || !Object.prototype.hasOwnProperty.call(data, "billingService")) return undefined;
        const named: unknown = (data as { billingService: unknown }).billingService;
        if (named === null) return null;
        return isApp(named) ? named : undefined;
    } catch {
        return undefined;
    }
};

/**
 * THE HOST'S ANSWER TO ITS BROKER, which asks who bills when a transaction first comes to its fuel step (./host.ts
 * `who_bills`), in the broker's form (JSON): the app's name; "" where the chain says nobody bills (the broker keeps
 * either until it ends); null where there is NO ANSWER (the broker keeps nothing, what waited goes on with nobody
 * asked for fuel, and it asks again at the next transaction).
 */
export const toldToBroker = (bills: WhoBills): string => JSON.stringify(bills === undefined ? null : (bills ?? ""));

/**
 * ONE PLACE'S OWN READING, kept. An app's name, or that nobody bills, is kept for the place's life: who bills is the
 * network's rule, and a page that outlives a change of it is loaded again. NO ANSWER is never kept: the next asking
 * reads again (asked by what needs it then, never by a timer). While one reading is under way, who asks is given
 * that reading: a second is not started beside it.
 * `read` is handed in BY EACH ASKING, and is the one used if a reading starts then: a place whose reader depends on
 * who is signed in (whose token the request carries) reads with the reader of now, never with an earlier one's.
 */
export type WhoBillsKept = (read: () => Promise<WhoBills>) => Promise<WhoBills>;
export const whoBillsKept = (): WhoBillsKept => {
    let kept: { bills: string | null } | undefined;
    let underWay: Promise<WhoBills> | undefined;
    return (read) => {
        if (kept) return Promise.resolve(kept.bills);
        underWay ??= Promise.resolve()
            .then(read)
            .catch((): WhoBills => undefined)
            .then((bills) => {
                underWay = undefined;
                if (bills !== undefined) kept = { bills };
                return bills;
            });
        return underWay;
    };
};
