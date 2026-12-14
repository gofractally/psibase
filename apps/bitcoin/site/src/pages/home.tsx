import { useEffect } from "react";
import { useLocation } from "react-router-dom";

import { BridgeSection } from "@/components/bridge";
import { WalletSection } from "@/components/wallet-section";

import { isMock } from "@/lib/keys-select";

/**
 * The app's first screen: the two parts under each other, as one page. The
 * Wallet and Bridge places of the first line are this same page, at the
 * part named.
 */
export const Home = () => {
    const { pathname } = useLocation();
    const atBridge = pathname === "/bridge";
    useEffect(() => {
        document.getElementById(atBridge ? "bridge" : "wallet")?.scrollIntoView({ block: "start" });
    }, [atBridge]);
    return (
        <div className="flex flex-1 flex-col">
            <WalletSection />
            {/* (The demo keys are nobody's account: there is no bridge to show for them.) */}
            {!isMock() && <BridgeSection />}
        </div>
    );
};
