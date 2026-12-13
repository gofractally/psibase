import { Lock } from "lucide-react";
import { Link } from "react-router-dom";

import { useAdminLogin } from "@/admin-login/gate";
import { useServerKeys } from "@/hooks/use-key-devices";
import { useMyProducer } from "@/hooks/use-producers";

import { Alert, AlertDescription, AlertTitle } from "@shared/shadcn/ui/alert";

import { vaultBanner } from "../lib/admin-login";

export const ProducerKeyLockedBanner = () => {
    const myProducer = useMyProducer();
    const { data: serverKeys } = useServerKeys();
    const { vault } = useAdminLogin();

    // The node's development secret unlocked the vault, not a passkey.
    // (The vault as the gate last read it: the pages are not shown at all
    // while it is not unlocked.)
    const said = vaultBanner(vault);
    if (said)
        return (
            <Alert variant="destructive" data-testid="vault-banner">
                <Lock />
                <AlertTitle>{said.title}</AlertTitle>
                <AlertDescription>
                    <p>{said.words}</p>
                </AlertDescription>
            </Alert>
        );

    // if node is not a producer or it doesn't have a signing key, don't show the banner
    if (!myProducer || !myProducer.auth.rawData) return null;

    const isSigningKeyUnlocked = serverKeys?.some(
        (key) => key.rawData === myProducer.auth.rawData,
    );

    // if the signing key is unlocked, don't show the banner
    if (isSigningKeyUnlocked) return null;

    return (
        <Alert variant="destructive">
            <Lock />
            <AlertTitle>Key device locked</AlertTitle>
            <AlertDescription>
                <p>
                    Unlock your block signing key device on the{" "}
                    <Link to="/keys-and-devices" className="underline">
                        Keys and Devices
                    </Link>{" "}
                    tab.
                </p>
            </AlertDescription>
        </Alert>
    );
};
