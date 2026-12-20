// The psi app's client plugin (../../client-plugin/api/src/lib.rs), as this
// page uses it. The page is a VIEW of it: everything it shows is the answer
// of one of the plugin's live queries (live.ts, queries/), and everything a
// person does here is one of these methods. Nothing else is asked of
// anything.
import { type ClientPlugin, clientPlugin } from "@psibase/common-lib";

/** A 64-bit amount, in the token's smallest unit, as a call carries it (format.ts, `u64`). */
type Units = number | string;

/** Each method answers the id of the transaction it sent. */
export type Methods = {
    /** Pays psi into a term's pool of the open closing. Not taken back. */
    bid: { args: { term: number; amount: Units }; result: string };
    /** Takes a closed pool's bonds as tokens, held at psi. */
    claim: { args: { closing: number; term: number }; result: string };
    /** Redeems a matured pool's bonds that were never taken as tokens: one psi each, sent to the person's own balance. */
    redeem: { args: { closing: number; term: number }; result: string };
    /** Redeems matured bond tokens held at psi: one psi each, sent to the person's own balance. */
    redeem_bonds: { args: { maturity: number; amount: Units }; result: string };
    /** Pays btc into today's pool. Not taken back. */
    bid_btc: { args: { amount: Units }; result: string };
    /** Takes the psi of a day that is over. */
    claim_day: { args: { day: number }; result: string };
    /** Pays a budget line what it is due. Anyone may. */
    pay_line: { args: { id: number }; result: string };
    /** Moves what is held at psi to the person's own balance. */
    take_out: { args: { token: number; amount: Units }; result: string };
    /** Accepts psi: the person's own action, which the Wallet asks about once and adds. "" where it was accepted before. */
    accept: { args: Record<string, never>; result: string };
};

/** What the page uses of the plugin's handle (a test plays exactly this). */
export type PsiPlugin = Pick<ClientPlugin<Methods, Record<string, never>>, "call" | "live" | "state" | "onState" | "onSession">;

export const connect = (): PsiPlugin => clientPlugin<Methods, Record<string, never>>();
