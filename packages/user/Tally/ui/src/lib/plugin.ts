import { z } from "zod";

import { AccountChangedError, account } from "@psibase/common-lib";

import { getCurrentUser } from "@shared/hooks/use-current-user";
import { tokens } from "@shared/lib/plugins";
import { queryClient } from "@shared/lib/query-client";
import { supervisor } from "@shared/lib/supervisor";

import { TALLY_SERVICE } from "./constants";
import { inviteCall } from "./invite-call";

// A permission prompt should return to this page, without an invite secret.
function promptReturn() {
    const returnPath =
        location.pathname === "/invite"
            ? "/invite"
            : location.pathname + location.search;
    return { enabled: true, returnPath };
}

// Tokens looks up the signed-in account itself. An absent holding is zero;
// a refusal or malformed response must not look like an empty wallet.
export async function fetchWalletBalance(tokenId: number): Promise<string> {
    const { service, plugin, intf, method } = tokens.helpers.getUserBalance;
    const row = await supervisor.functionCall(
        { service, plugin: plugin ?? "plugin", intf, method, params: [tokenId] },
        promptReturn(),
    );
    if (row == null) return "0";
    return z.object({
        tokenId: z.literal(tokenId),
        balance: z.string().regex(/^\d+(\.\d+)?$/),
    }).parse(row).balance;
}

// Tally exports WIT interfaces, not a host-only client plugin. As in Escrow,
// check the account immediately before asking the per-call plugin to act.
export async function tallyCall(method: string, params: unknown[]) {
    const user = getCurrentUser();
    if (!user) throw new Error("Sign in to continue.");
    const call = async (method: string, params: unknown[]) => {
        const now = await account.refresh();
        if (now !== undefined && now !== user) {
            void queryClient.resetQueries();
            throw new AccountChangedError(user, now);
        }
        return supervisor.functionCall(
            { service: TALLY_SERVICE, plugin: "plugin", intf: "api", method, params },
            promptReturn(),
        );
    };
    switch (method) {
        case "createInvite":
        case "createInvitedGroup":
        case "addGroupInvite":
        case "renewGroupInvite":
            return inviteCall(call, method, params);
        default:
            return call(method, params);
    }
}
