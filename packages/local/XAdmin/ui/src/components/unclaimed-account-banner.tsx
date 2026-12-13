import { KeyRound } from "lucide-react";
import { Link } from "react-router-dom";

import { Alert, AlertDescription, AlertTitle } from "@shared/shadcn/ui/alert";

import { useClaimable } from "../hooks/use-claimable";

/** On every admin page of a booted node whose producer's account nobody has claimed (gofractally/psibase#2529). */
export const UnclaimedAccountBanner = () => {
    const { account } = useClaimable();
    if (!account) return null;
    return (
        <Alert data-testid="unclaimed-banner">
            <KeyRound />
            <AlertTitle>@{account} is unclaimed</AlertTitle>
            <AlertDescription>
                <p>
                    This node's producer account has no key of its own yet, so
                    nobody can sign in as @{account}.{" "}
                    <Link className="underline" to="/setup/claim">
                        Claim your account
                    </Link>
                </p>
            </AlertDescription>
        </Alert>
    );
};
