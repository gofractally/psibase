// THE MINER'S POT (packages/user/Mining): the mining service pays each
// window's pot from ITS OWN BALANCE of the network's token, and nothing
// fills that balance but a payment to the service. The operator makes one
// here: an ordinary transfer from the producer's account to `mining`, sent
// as the producer's account and signed by the node's vault after one touch
// of the admin's passkey (the path of open-signup.ts, and the same builder
// of the page's wasm, `transactions.pay`). Its claim names the code that
// checks the vault's key by the id the node lists for it at this payment
// (`checker`, handed in by `send`: src/lib/producer-send.ts).
import { transactions } from "wasm-transpiled";

import { adminGraphql } from "./admin-graphql";
import { type AsProducer, asProducer } from "./open-signup";
import { type MinerPot, POT_ASK } from "./miner-pot-words";
import { amountUnits } from "./signup-amounts";

/** The mining service's account. */
export const MINER = "mining";

/**
 * The pot as the mining service says it. Nothing: this network has no
 * mining service, or mining has not been started on it (it pays in no
 * token yet).
 */
export const readMinerPot = async (): Promise<MinerPot | undefined> => {
    let answer: { rules?: { token: number; tokenLabel: string; precision: number; pot: string; holds: string } | null };
    try {
        answer = await adminGraphql(POT_ASK, { service: MINER });
    } catch {
        return undefined;
    }
    const rules = answer?.rules;
    if (!rules || !rules.token) return undefined;
    return { token: rules.token, tokenLabel: rules.tokenLabel, precision: rules.precision, pot: BigInt(rules.pot), holds: BigInt(rules.holds) };
};

/** Pays `amount` (a decimal of the pot's token) from the producer's account to the mining service: one touch. */
export const payMinerPot = async (how: AsProducer & { amount: string }): Promise<void> => {
    const pot = await readMinerPot();
    if (!pot) throw new Error("Mining has not been started on this network: there is no pot to pay.");
    const amount = amountUnits(how.amount, pot.precision);
    if (amount <= 0n) throw new Error("Nothing to pay: the amount is zero.");
    const { send, producerKey } = await asProducer(how);
    await send(`Paying ${how.amount} to the miner's pot`, (at, checker) =>
        transactions.pay(how.producer, producerKey, checker, MINER, pot.token, amount, "for the miner's pot", at),
    );
    how.progress("Done.");
};
