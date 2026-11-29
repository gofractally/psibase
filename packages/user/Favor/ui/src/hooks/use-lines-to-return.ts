import { useCallback, useMemo } from "react";
import { useLocalStorage } from "usehooks-ts";

import type { ReturnableLine } from "@/components/lines-to-return";
import { useAccountGroups } from "@/hooks/use-account-groups";
import { useAssetMap } from "@/hooks/use-assets";
import { useFavorContacts } from "@/hooks/use-favor-contacts";
import { mergeCounterparties } from "@/lib/account-groups";

/**
 * Lines other people extended to you that you have not returned, in any
 * currency, minus the ones you said "not now" to on this device. The Accounts
 * page lists them and the sidebar counts them.
 */
export function useLinesToReturn() {
    const { savings, loans } = useAccountGroups();
    const { label } = useFavorContacts("/accounts");
    const { symbolOf, precisionOf } = useAssetMap();
    const [dismissed, setDismissed] = useLocalStorage<string[]>(
        "favor.accounts.dismissedReturns",
        [],
    );

    const items = useMemo<ReturnableLine[]>(
        () =>
            mergeCounterparties(savings, loans)
                .filter((r) => r.lineFromThem && !r.lineToThem)
                .map((r) => ({
                    key: `${r.counterparty}:${r.assetId}`,
                    counterparty: r.counterparty,
                    title: label(r.counterparty),
                    symbol: symbolOf(r.assetId),
                    precision: precisionOf(r.assetId),
                    line: r.lineFromThem!,
                }))
                .filter((item) => !dismissed.includes(item.key)),
        [savings, loans, dismissed, label, symbolOf, precisionOf],
    );

    const dismiss = useCallback(
        (item: ReturnableLine) =>
            setDismissed((prev) =>
                prev.includes(item.key) ? prev : [...prev, item.key],
            ),
        [setDismissed],
    );

    return { items, dismiss };
}
