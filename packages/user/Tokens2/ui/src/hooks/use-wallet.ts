import type { Home } from "@/lib/plugin";
import type { Wallet } from "@/lib/schemas";

import { createContext, useContext, useSyncExternalStore } from "react";

import { type StoreState, WalletStore, type WalletView } from "@/lib/store";
import { noteTokens } from "@/lib/wallet";
import { walletPlugin } from "@/lib/wallet-plugin";

let made: WalletStore | undefined;

/**
 * The page's one store: it subscribes to the plugin and reads when first
 * asked for. Asking for it is what connects the page to the wallet's
 * client plugin (the host is attached to and starts the plugin): it is
 * asked for only on behalf of somebody who is signed in.
 */
export const walletStore = (): WalletStore => {
    if (!made) {
        made = new WalletStore(walletPlugin(), noteTokens);
        made.start();
    }
    return made;
};

const NOTHING: StoreState = { home: null, liveness: null, view: null };
const nothing = () => NOTHING;
const never = () => () => {};

/**
 * What the store holds now, drawn again whenever it changes.
 *
 * `signedIn`: whether the legacy side says somebody is signed in. For
 * NOBODY the store is not made: a visitor's page attaches to no host and
 * no client plugin is started or fetched for it; it loads what it loaded
 * before the wallet had a client plugin. (Once made, the store stays: an
 * account that signs out in this tab leaves it as it is.)
 */
export const useWalletStore = (signedIn: boolean): StoreState => {
    const store = signedIn || made ? walletStore() : undefined;
    return useSyncExternalStore(
        store ? store.subscribe : never,
        store ? store.getState : nothing,
        store ? store.getState : nothing,
    );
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
