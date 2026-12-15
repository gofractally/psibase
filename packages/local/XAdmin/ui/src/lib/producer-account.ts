// THE PRODUCER'S ACCOUNT, read from the chain, and its hand-over BY HAND
// to keys the person pastes (lib/handover-block.ts; Setup, configuration/
// producer-account.tsx). That hand-over is ONE transaction as the
// producer's account, built by the page's wasm (`transactions.handOver`),
// signed by the node's vault after a touch taken at that press (the path
// of open-signup.ts) and waited for until it is in a block. (The way by a
// visit to the sign-in page builds and signs nothing in the page:
// lib/handover-finish.ts.)
import { transactions } from "wasm-transpiled";

import { adminGraphql } from "./admin-graphql";
import { type HandoverBlock } from "./handover-block";
import { type AsProducer, asProducer } from "./open-signup";
import { type ProducerStanding, standingOf } from "./producer-standing";

/** How the producer's account stands, as the chain's own services say it (`accounts`, `auth-sig`). */
export const readProducerStanding = async (producer: string): Promise<ProducerStanding> => {
    const account = await adminGraphql<{ getAccount: { authService: string } | null }>(
        `{ getAccount(accountName: "${producer}") { authService } }`,
        { service: "accounts" },
    );
    const keys = await adminGraphql<{ account: { owner: unknown; active: unknown } | null }>(
        `{ account(name: "${producer}") { owner { seq } active { seq } } }`,
        { service: "auth-sig" },
    );
    return standingOf(account?.getAccount?.authService, !!keys?.account?.owner && !!keys.account.active);
};

/** Hands the producer's account to the keys of `block`: one touch. */
export const handOver = async (how: AsProducer & { block: HandoverBlock }): Promise<void> => {
    if (how.block.account !== how.producer) throw new Error(`These keys are for ${how.block.account}, not for ${how.producer}.`);
    const { send, producerKey } = await asProducer(how);
    await send(`Handing ${how.producer} to your passkey`, (at) =>
        transactions.handOver(
            how.producer,
            producerKey,
            { key: how.block.owner.key, seq: how.block.owner.seq },
            { key: how.block.active.key, seq: how.block.active.seq },
            at,
        ),
    );
    how.progress("Done.");
};
