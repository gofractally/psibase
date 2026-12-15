// THE PRODUCER'S ACCOUNT, read from the chain: how it stands, and whether
// its keys are the ones a return carried. (Its hand-over builds and signs
// nothing in the page: lib/handover-finish.ts.)
import { adminGraphql } from "./admin-graphql";
import { type HandoverBlock } from "./handover-block";
import { type ProducerStanding, keysOnChain, standingOf } from "./producer-standing";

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

/** Whether the account is already on exactly these keys, as the chain says (lib/producer-standing.ts). */
export const keysAreOnChain = (block: HandoverBlock): Promise<boolean> => keysOnChain(block, adminGraphql);
