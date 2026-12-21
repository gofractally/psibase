import { acceptanceQuery } from "@/generated/acceptance.pql";
import { zHolderStanding } from "@/lib/schemas";
import { noteTokens } from "@/lib/wallet";

import { tokenOfAnswer } from "./use-live-wallet";
import { useLiveQuery } from "./use-live-query";

/**
 * Where the signed-in user stands with a token, as the client plugin
 * answers it from the chain: has it accepted the token, did the issuer
 * approve or reject it in advance, and the token with its issuer and what
 * the issuer may do. A live query, open while a page is about to offer
 * the token's acceptance (`enabled`): it is answered again when something
 * of the user's changed (its own acceptance among them).
 */
export const useAcceptance = (user: string, tokenId: number, enabled = true) =>
    useLiveQuery(
        "acceptance",
        acceptanceQuery,
        enabled && user !== "" ? { token: tokenId } : undefined,
        user,
        (data) => {
            if (!data.acceptance) return undefined;
            const found = {
                token: tokenOfAnswer(data.acceptance.token),
                accepted: data.acceptance.accepted,
                standing: zHolderStanding.parse(data.acceptance.standing),
                refused: data.acceptance.refused,
            };
            noteTokens([found.token]);
            return found;
        },
    );
