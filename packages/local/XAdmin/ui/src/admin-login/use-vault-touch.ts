// The touch of THIS node's admin, for a page that changes the vault
// (src/lib/vault-touch.ts): the passkey's, or the box that asks for the
// secret key (key-screens.tsx), by what the node says its admin is.
import { useMemo } from "react";

import { type VaultTouch, vaultTouchFor } from "../lib/vault-touch";
import { useAdminLogin } from "./gate";
import { useKeyConfirm } from "./key-screens";

export const useVaultTouch = (): VaultTouch => {
    const { state } = useAdminLogin();
    const askKey = useKeyConfirm();
    const byKey = state?.keyAdmin === true;
    // (The same while the node's word is the same: a page's callbacks that hold it are not made anew at every draw.)
    return useMemo(
        () => vaultTouchFor(byKey, askKey, navigator.credentials),
        [byKey, askKey],
    );
};
