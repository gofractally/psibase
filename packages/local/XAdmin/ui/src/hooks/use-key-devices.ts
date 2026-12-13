import { useMutation } from "@tanstack/react-query";

import { chain } from "@/lib/chain-endpoints";
import { hexDERPublicKeyToCryptoKey } from "@/lib/keys";
import { queryKeys } from "@/lib/query-keys";

export const useAddServerKey = () =>
    useMutation<CryptoKey, string, void>({
        mutationKey: queryKeys.addServerKey,
        // The claim of the block-signing key in the node's vault: no
        // device, no key made here (src/lib/vault-key.ts).
        mutationFn: async () =>
            hexDERPublicKeyToCryptoKey(
                (await chain.vaultBlockSigningKey()).rawData,
            ),
        onError: (err) => {
            console.log("Error adding server key:", err);
        },
    });
