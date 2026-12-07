import type { LiveStatus } from "./use-live-wallet";
import type { Fuel, Wallet } from "@/lib/schemas";

import { createContext, useContext } from "react";

export type WalletContextValue = {
    user: string;
    wallet: Wallet;
    status: LiveStatus;
    /**
     * What the billing service's plugin said of the user's fuel (its
     * credit there and what waits in the escrow), if it said anything:
     * handed to the wallet's client plugin, which words the fuel row.
     */
    fuel?: Fuel;
    /** Changes when something of the user's did (`useWalletStamp`). */
    stamp: string;
};

export const WalletContext = createContext<WalletContextValue | null>(null);

/** The live wallet, or `null` outside a signed-in page (the sidebar). */
export const useOptionalWallet = () => useContext(WalletContext);

/**
 * The signed-in user and their live wallet. Pages are only rendered once
 * there is one (see the layout), so they need no loading state for it.
 */
export const useWallet = (): WalletContextValue => {
    const value = useContext(WalletContext);
    if (!value) throw new Error("useWallet outside a signed-in page");
    return value;
};
