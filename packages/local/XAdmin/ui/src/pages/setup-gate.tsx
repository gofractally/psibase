import { useEffect, useState } from "react";
import { Navigate, Outlet } from "react-router-dom";

import { BootSuccess } from "@/components/boot-success";

import { tabBootMark } from "@/lib/boot-mark";
import { type BootState } from "@/lib/boot-run";
import { ANSWER } from "@/lib/boot-chain";
import { setupOnLoad, within } from "@/lib/boot-state";
import { chain } from "@/lib/chain-endpoints";

import { SetupWrapper } from "./setup-wrapper";

/**
 * The pages that make or join a chain, as they are loaded: the node is asked
 * once whether it has a chain, and one that has is shown the admin pages
 * (where an unfinished boot is said), or, if this tab started the boot and
 * its person was not shown its end, that end. Asked at load only: a boot this tab
 * starts makes the chain while its page is open, and that page stays.
 */
export const SetupGate = () => {
    const [asked, setAsked] = useState<{ state: BootState | undefined }>();
    useEffect(() => {
        let gone = false;
        within(ANSWER, "whether it has a chain", chain.bootState()).then(
            (state) => {
                if (gone) return;
                // (No chain as the page is loaded: a boot this tab started before came to nothing, and is not
                // remembered. Once, here: the boot this page goes on to start sets it after.)
                if (state && !state.chain) tabBootMark().clear();
                setAsked({ state });
            },
            () => gone || setAsked({ state: undefined }),
        );
        return () => {
            gone = true;
        };
    }, []);
    if (!asked) return null;
    const mark = tabBootMark().get();
    const shown = setupOnLoad(asked.state, !!mark);
    // (This tab started the boot the node says is whole: its person is told, as at the boot's own end.)
    if (shown === "told")
        return (
            <SetupWrapper>
                <BootSuccess installed={mark?.packages} />
            </SetupWrapper>
        );
    if (shown === "admin") return <Navigate to="/dashboard" replace />;
    return <Outlet />;
};
