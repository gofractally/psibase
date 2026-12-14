// The places where this app meets the rest of psibase. The wallet's own data
// comes from Bitcoin servers and its keys from keys.ts; everything else that
// needs the host (who is signed in, where the vault lives) is here, so it
// can be wired in one file.
import { dock, ownsTab, siblingUrl, withDockReturn } from "@psibase/common-lib";

import { isMock } from "@/lib/keys-select";

import { AccountMenu } from "@shared/components/account-menu";

/**
 * The right end of the top bar: the shared account menu. With demo keys
 * there is no account, and the menu (which talks to the supervisor) is left
 * out.
 */
export const AccountMenuSlot = () => (isMock() ? null : <AccountMenu />);

/** The vault's host name as shown in the security notes: vault.<root>. */
export const vaultHost = (): string => {
    try {
        return new URL(siblingUrl(null, "vault", "/")).host;
    } catch {
        return "the vault";
    }
};

/**
 * TO A PAGE OF THE VAULT'S OWN (its passkey page, the page that shows the
 * recovery words, the page that takes a phrase in), and back. Such a page
 * is shown only at the top of a tab, never in a frame.
 *
 * At the top of its own tab the wallet goes there, as it always has.
 *
 * IN THE DOCK (a frame of `home.<network>`; gofractally/psibase#2514) the
 * frame cannot go there: it may not move the tab (its sandbox), and moving
 * ITSELF there left an empty box, because the vault's page refuses to be
 * framed. The one thing a framed page may ask of the dock is its OWN page
 * at the top (`dock.leave`: Supervisor/DOCK-APPS.md, section 4). So the tab
 * is taken to this same place in the wallet at the wallet's own address,
 * marked `from=dock`. There NOTHING HAPPENS WITHOUT A PRESS (an address
 * must not be able to open the vault's question by itself): the person
 * presses the same button again, the vault's page opens, and what it
 * returns to carries the library's mark, so that the tab ends in the dock
 * again, at this place in the wallet (common-lib `withDockReturn`).
 */
const FROM_DOCK = "btcwallet.from-dock";
const cameFromDock = (): boolean => {
    try {
        if (!ownsTab()) return false;
        if (new URLSearchParams(window.location.search).get("from") === "dock") sessionStorage.setItem(FROM_DOCK, "1");
        return sessionStorage.getItem(FROM_DOCK) === "1";
    } catch {
        return false;
    }
};
// (Read as the page loads: the router may drop the mark from the address.)
const fromDock = cameFromDock();

/** Whether the tab was taken here from the dock for a step only the top of a tab can make: the page then says so. */
export const steppedOutOfDock = (): boolean => fromDock;

export const toVaultPage = async (address: (returnTo: string) => string | Promise<string>): Promise<void> => {
    const here = `${window.location.pathname}${window.location.search}${window.location.hash}`;
    if (!ownsTab()) {
        const to = new URL(window.location.href);
        to.searchParams.set("from", "dock");
        return dock.leave(to.href);
    }
    if (!fromDock) return void window.location.assign(await address(window.location.href));
    // The way back is the dock, at this place: the mark is the library's, and it leads nowhere else.
    const back = new URL(withDockReturn(here), window.location.origin);
    back.searchParams.delete("from");
    try {
        sessionStorage.removeItem(FROM_DOCK);
    } catch {
        // The mark stays for this tab's session: the next return goes to the dock too.
    }
    window.location.assign(await address(back.href));
};

/**
 * Goes to the vault's own page for this account (lock, back up, restore),
 * which returns here. The address comes from the vault, through the keys.
 */
export const openVault = (): Promise<void> =>
    toVaultPage(async (returnTo) => (await import("@/lib/keys-vault")).vaultPageUrl(returnTo));

/**
 * Goes to the vault's page that shows this wallet's 24 recovery words,
 * after the passkey. The words are shown there, on the vault's origin;
 * this app never receives them.
 */
export const showRecoveryPhrase = (): Promise<void> =>
    toVaultPage(async (returnTo) => (await import("@/lib/keys-vault")).recoveryPhraseUrl(returnTo));

/**
 * Goes to the vault's page that takes in an existing wallet's recovery
 * phrase. The words are typed there, never here.
 */
export const importWallet = (): Promise<void> =>
    toVaultPage(async (returnTo) => (await import("@/lib/keys-vault")).importWalletUrl(returnTo));
