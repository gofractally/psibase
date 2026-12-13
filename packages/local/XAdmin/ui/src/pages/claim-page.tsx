import { useRef } from "react";
import { Navigate, useNavigate } from "react-router-dom";

import { ClaimAccount } from "@/components/claim-account";

import { useClaimable } from "../hooks/use-claimable";
import { SetupWrapper } from "./setup-wrapper";

/**
 * The step "Claim your account" by itself: where an admin lands on a
 * booted node whose producer's account nobody has claimed (after a reload
 * of the wizard, or days later). Once the step has been shown it stays
 * until the admin leaves it: a claim that succeeds makes the account
 * claimed, and its last screen is still to be read.
 */
export const ClaimPage = () => {
    const navigate = useNavigate();
    const { account, isLoading } = useClaimable();
    const shown = useRef<string>(undefined);
    shown.current ??= account;
    if (!shown.current)
        return isLoading ? null : <Navigate to="/dashboard" replace />;
    return (
        <SetupWrapper>
            <ClaimAccount
                account={shown.current}
                onDashboard={() => navigate("/dashboard")}
            />
        </SetupWrapper>
    );
};
