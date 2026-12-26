import { useMemo } from "react";

import { useAssetMap } from "@/hooks/use-assets";
import { useCreditLines, useObligations } from "@/hooks/use-tally-data";
import {
    type GroupedAccount,
    groupByCounterpartyAndAsset,
    mergeCreditLines,
} from "@/lib/account-groups";

import { useCurrentUser } from "@shared/hooks/use-current-user";

export function useAccountGroups(): {
    user: string | null | undefined;
    savings: GroupedAccount[];
    loans: GroupedAccount[];
    isLoading: boolean;
    isError: boolean;
    retry: () => void;
} {
    const { data: user } = useCurrentUser();
    const assets = useAssetMap();
    const { byId, precisionOf, isSuccess: assetsReady } = assets;
    const obligations = useObligations();
    const credit = useCreditLines();
    const { data: obs = [] } = obligations;
    const { data: lines = [] } = credit;
    const isError = assets.isError || obligations.isError || credit.isError;

    const knownLines = useMemo(
        () => lines.filter((line) => byId.has(line.assetId)),
        [lines, byId],
    );

    const savings = useMemo(() => {
        if (!user || !assetsReady) return [];
        return mergeCreditLines(
            groupByCounterpartyAndAsset(
                obs.filter((o) => o.creditor === user && byId.has(o.assetId)),
                (o) => o.debtor,
                precisionOf,
            ),
            knownLines,
            "savings",
            user,
        );
    }, [obs, knownLines, user, precisionOf, assetsReady, byId]);

    const loans = useMemo(() => {
        if (!user || !assetsReady) return [];
        return mergeCreditLines(
            groupByCounterpartyAndAsset(
                obs.filter((o) => o.debtor === user && byId.has(o.assetId)),
                (o) => o.creditor,
                precisionOf,
            ),
            knownLines,
            "loan",
            user,
        );
    }, [obs, knownLines, user, precisionOf, assetsReady, byId]);

    return {
        user,
        savings,
        loans,
        // An incomplete ledger must never be presented as a zero balance.
        isLoading:
            !isError &&
            (assets.isPending || obligations.isPending || credit.isPending),
        isError,
        retry: () => {
            if (assets.isError) void assets.refetch();
            if (obligations.isError) void obligations.refetch();
            if (credit.isError) void credit.refetch();
        },
    };
}
