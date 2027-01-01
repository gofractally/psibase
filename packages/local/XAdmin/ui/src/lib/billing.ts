// WHO BILLS ON THIS NETWORK, AS THE CHAIN SAYS IT, and what the admin page
// asks of that service.
//
// Transact names the service that bills, or none: the field `billingService`
// of its query side, at `transact`'s host. The page names no billing account
// of its own. The Node Specs tab asks the named account what a node of the
// network needs (`getServerSpecs`), and the sign-up account's fuel is paid
// into what the named account holds for it (src/lib/open-signup.ts).
//
// WHERE TRANSACT NAMES NONE the network has no billing service: nothing more
// is asked, nothing is paid, and the chain is not asked again on a timer. AN
// ANSWER THAT DID NOT COME OR DOES NOT SAY (no such field, a name that is no
// name) IS NEVER TAKEN FOR "NOBODY BILLS": it is an error, which names the
// route.
//
// THE CLICK THAT OPENS SIGN-UP ASKS AFRESH (`whoBillsNow`), and acts only
// where the answer is the one the tab was drawn from
// (src/lib/open-signup.ts, `openSignupAtClick`).
import type { QueryClient } from "@tanstack/react-query";
import { z } from "zod";

import { sayError, u64, understood } from "./node-answers.ts";
import { amountUnits } from "./signup-amounts.ts";

/** A GraphQL query asked of one service's host: what it answers as `data` (src/lib/admin-graphql.ts). */
export type Ask = (query: string, options: { service: string }) => Promise<unknown>;

const WhoBills = z.object({ billingService: z.string().min(1).nullable() });

/** The account Transact names as billing; `null` where it names none. */
export const whoBills = async (ask: Ask): Promise<string | null> =>
    understood("transact, billingService", WhoBills, await ask("{ billingService }", { service: "transact" })).billingService;

/**
 * The query of who bills, as a query client takes it: the key its answer is
 * held under, and how it is asked. The page has one
 * (src/hooks/use-server-specs.ts, `billingServiceQuery`).
 */
export interface WhoBillsQuery {
    queryKey: readonly unknown[];
    queryFn: () => Promise<string | null>;
}

/**
 * WHO BILLS, ASKED NOW: what the click that opens sign-up holds against
 * the answer its tab was drawn from (src/lib/open-signup.ts,
 * `openSignupAtClick`). A request goes out at this call
 * (one of this query that is on its way already is waited for instead),
 * whatever answer `client` holds for the query and however fresh it takes
 * that answer to be, and the answer that comes replaces the held one, so the
 * tab shows what the click found. It is asked once: a request that fails,
 * or an answer that does not say, is the click's error, and the held answer
 * is not acted on in its place.
 */
export const whoBillsNow = (client: Pick<QueryClient, "fetchQuery">, query: WhoBillsQuery): Promise<string | null> =>
    client.fetchQuery({ ...query, staleTime: 0 });

/** What the Node Specs tab says where nobody bills. */
export const NO_BILLING_SERVICE = "This network has no billing service, so it states no specs for a node.";

/** What the Node Specs tab says where the specs could not be read: what was asked for, then the error's own words. */
export const specsAskFailed = (error: unknown): string => `What a node of this network needs could not be read: ${sayError(error)}`;

/** What the Sign-up tab says where the chain did not say who bills. */
export const billsAskFailed = (error: unknown): string =>
    `Who bills on this network could not be read, so this tab cannot say what the sign-up account needs: ${sayError(error)}`;

/**
 * The Sign-up tab's first sentence. `bills`: the account Transact names,
 * `null` where it names none, `undefined` while it has not said. Who pays for
 * an invitation is said only once the chain has said who bills.
 */
export const signupIntro = (bills: string | null | undefined): string =>
    "This node invites each new person as one account of the chain" +
    (bills === undefined
        ? "."
        : bills === null
          ? ". This network has no billing service: an invitation costs that account nothing and carries no gift."
          : " and pays for the invitation out of that account's balance.");

/** What a node of the network needs, as its billing service states it; `billing: null` where the network has none. */
export type NodeSpecs =
    | { billing: null }
    | {
          billing: string;
          bandwidthBps: number;
          storageBytes: number;
          recommendedMinMemoryBytes: number;
      };

const ServerSpecs = z.object({
    getServerSpecs: z.object({
        netBps: u64,
        storageBytes: u64,
        recommendedMinMemoryBytes: u64,
    }),
});

export const nodeSpecs = async (ask: Ask): Promise<NodeSpecs> => {
    const billing = await whoBills(ask);
    if (billing === null) return { billing };
    const query = "{ getServerSpecs { netBps storageBytes recommendedMinMemoryBytes } }";
    const specs = understood(`${billing}, getServerSpecs`, ServerSpecs, await ask(query, { service: billing })).getServerSpecs;
    return {
        billing,
        bandwidthBps: specs.netBps,
        storageBytes: specs.storageBytes,
        recommendedMinMemoryBytes: specs.recommendedMinMemoryBytes,
    };
};

/** The sign-up account's fuel, as the page's wasm takes it (wasm/wit/world.wit, `fuel`). */
export interface SignupFuel {
    billing: string;
    token: number;
    amount: bigint;
}

/** What opening sign-up pays on a network that bills: `null` where the network has no billing service. */
export type SignupPayments = {
    fuel: SignupFuel;
    /** The token both are paid in, and what the account is sent to hand out. */
    token: number;
    balance: bigint;
} | null;

/**
 * WHAT OPENING SIGN-UP PAYS. `billing`: the account Transact names
 * (`whoBills`). Where it names none, nothing: the sign-up account is made
 * with no fuel payment, and there is no token to accept or to hand out.
 * Where it names one: the fuel, paid into what that account holds for the
 * sign-up account, and the balance, both in the token the network bills in
 * (`info`, as the sign-up service says it) and as the decimals `typed`.
 */
export const signupPayments = (
    billing: string | null,
    info: { token?: number | null; precision?: number | null },
    typed: { fuel: string; balance: string },
): SignupPayments => {
    if (billing === null) return null;
    if (info.token == null || info.precision == null)
        throw new Error("This network bills in no token yet: there is nothing to give the sign-up account.");
    return {
        fuel: { billing, token: info.token, amount: amountUnits(typed.fuel, info.precision) },
        token: info.token,
        balance: amountUnits(typed.balance, info.precision),
    };
};
