import type { Asset } from "@/lib/graphql";

import { useLocalStorage } from "usehooks-ts";

import { defaultAssetId } from "@/components/asset-select";

/** Accounts and new payments share one currency preference on this device. */
export function usePreferredAsset(assets: Asset[]) {
    const [stored, setAssetId] = useLocalStorage<number | null>(
        "tally.accounts.assetId",
        null,
    );
    const assetId =
        assets.find((a) => a.id === stored)?.id ?? defaultAssetId(assets);
    return { assetId, setAssetId };
}
