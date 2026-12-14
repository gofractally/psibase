import { Lock } from "lucide-react";

import { useAdminLogin } from "@/admin-login/gate";

import { Alert, AlertDescription, AlertTitle } from "@shared/shadcn/ui/alert";

import { vaultBanner } from "../lib/admin-login";

/**
 * What the admin pages say of the node's vault: that the node's development
 * secret unlocked it, not a passkey. (A vault that is not unlocked has no
 * banner: the pages are not shown then. The node's block-signing key is in
 * the vault; there is no key device to unlock.)
 */
export const ProducerKeyLockedBanner = () => {
    const { vault } = useAdminLogin();
    const said = vaultBanner(vault);
    if (!said) return null;
    return (
        <Alert variant="destructive" data-testid="vault-banner">
            <Lock />
            <AlertTitle>{said.title}</AlertTitle>
            <AlertDescription>
                <p>{said.words}</p>
            </AlertDescription>
        </Alert>
    );
};
