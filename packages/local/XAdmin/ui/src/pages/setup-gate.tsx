import { useEffect, useState } from "react";
import { Navigate, Outlet } from "react-router-dom";

import { type BootState } from "@/lib/boot-run";
import { ANSWER } from "@/lib/boot-chain";
import { setupOnLoad, within } from "@/lib/boot-state";
import { chain } from "@/lib/chain-endpoints";

/**
 * The pages that make or join a chain, as they are loaded: the node is asked
 * once whether it has a chain, and one that has is shown the admin pages
 * (where an unfinished boot is said). Asked at load only: a boot this tab
 * starts makes the chain while its page is open, and that page stays.
 */
export const SetupGate = () => {
    const [asked, setAsked] = useState<{ state: BootState | undefined }>();
    useEffect(() => {
        let gone = false;
        within(ANSWER, "whether it has a chain", chain.bootState()).then(
            (state) => gone || setAsked({ state }),
            () => gone || setAsked({ state: undefined }),
        );
        return () => {
            gone = true;
        };
    }, []);
    if (!asked) return null;
    if (setupOnLoad(asked.state) === "admin") return <Navigate to="/dashboard" replace />;
    return <Outlet />;
};
