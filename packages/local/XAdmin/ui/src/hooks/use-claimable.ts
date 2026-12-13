import { useQuery } from "@tanstack/react-query";

import { siblingUrl } from "@psibase/common-lib";

import { useAdminLogin } from "@/admin-login/gate";
import { adminFetch } from "@/lib/admin-fetch";
import { claimStepFor, readStanding } from "@/lib/claim-account";

import { useChainReady } from "./use-statuses";

/** Where a chain service's queries are asked from the admin pages. */
export const serviceGraphql = (service: string) =>
    siblingUrl(null, service, "/graphql");

/** How `account` stands on the chain (src/lib/claim-account.ts). */
export const chainStanding = (account: string) =>
    readStanding(
        (address, init) => adminFetch(address, init as never),
        serviceGraphql,
        account,
    );

/**
 * The producer's account of the chain this node booted, while nobody has
 * claimed it (gofractally/psibase#2529): the vault names the account, the
 * chain says it is still as the boot left it. Nothing otherwise, and
 * nothing while either is not known.
 */
export const useClaimable = (): { account?: string; isLoading: boolean } => {
    const { vault } = useAdminLogin();
    const ready = useChainReady();
    const named =
        vault && vault !== "absent" ? vault.claimable : undefined;
    const { data: standing, isLoading } = useQuery({
        queryKey: ["claimStanding", named],
        queryFn: () => chainStanding(named!),
        enabled: !!named && ready,
        refetchInterval: 15000,
    });
    return {
        account: claimStepFor(named, standing),
        isLoading: !!named && ready && isLoading,
    };
};
