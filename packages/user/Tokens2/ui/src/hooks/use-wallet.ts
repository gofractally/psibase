import type { Home } from "@/lib/plugin";
import type { Wallet } from "@/lib/schemas";

import { createContext, useContext, useSyncExternalStore } from "react";

import { WalletStore, type WalletView } from "@/lib/store";
import { noteTokens } from "@/lib/wallet";
import { walletPlugin } from "@/lib/wallet-plugin";

let made: WalletStore | undefined;

/** The page's one store: it subscribes to the plugin and reads when first asked for. */
export const walletStore = (): WalletStore => {
    if (!made) {
        made = new WalletStore(walletPlugin(), noteTokens);
        made.start();
    }
    return made;
};

/** What the store holds now, drawn again whenever it changes. */
export const useWalletStore = () => {
    const store = walletStore();
    return useSyncExternalStore(store.subscribe, store.getState);
};

export type WalletContextValue = {
    user: string;
    /** What the screens draw: the plugin's rows, as given. */
    view: WalletView;
    /** The head of the first screen, in the plugin's words. */
    home: Home;
    /** The raw rows the legacy write forms check against; nothing drawn. */
    wallet: Wallet;
};

export const WalletContext = createContext<WalletContextValue | null>(null);

/** The wallet, or `null` outside a signed-in page (the sidebar). */
export const useOptionalWallet = () => useContext(WalletContext);

/**
 * The signed-in user and their wallet. Pages are only rendered once
 * there is one (see the layout), so they need no loading state for it.
 */
export const useWallet = (): WalletContextValue => {
    const value = useContext(WalletContext);
    if (!value) throw new Error("useWallet outside a signed-in page");
    return value;
};
