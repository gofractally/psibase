// The places where this app meets the rest of psibase. The wallet's own data
// comes from Bitcoin servers and its keys from keys.ts; everything else that
// needs the host (who is signed in, where the vault lives) is here, so it
// can be wired in one file.
import { siblingUrl } from "@psibase/common-lib";

import { isMock } from "@/lib/keys-select";

import { AccountMenu } from "@shared/components/account-menu";

/**
 * The right end of the top bar: the shared account menu. With demo keys
 * there is no account, and the menu (which talks to the supervisor) is left
 * out.
 */
export const AccountMenuSlot = () => (isMock() ? null : <AccountMenu />);

/**
 * Where "Sign in" goes: the network's sign-in page, which returns here. A
 * name and a passkey; nobody is asked which account to use unless they
 * have several.
 */
export const signInUrl = (): string =>
    `${siblingUrl(null, "supervisor", null)}/sign-in.html?${new URLSearchParams({
        app: window.location.hostname.split(".")[0],
        path: window.location.pathname + window.location.search,
    })}`;

/** The vault's host name as shown in the security notes: vault.<root>. */
export const vaultHost = (): string => {
    try {
        return new URL(siblingUrl(null, "vault", "/")).host;
    } catch {
        return "the vault";
    }
};

/**
 * Goes to the vault's own page for this account (lock, back up, restore),
 * which returns here. The address comes from the vault, through the keys.
 */
export const openVault = async (): Promise<void> => {
    const { vaultPageUrl } = await import("@/lib/keys-vault");
    window.location.assign(await vaultPageUrl(window.location.href));
};

/**
 * Goes to the vault's page that shows this wallet's 24 recovery words,
 * after the passkey. The words are shown there, on the vault's origin;
 * this app never receives them.
 */
export const showRecoveryPhrase = async (): Promise<void> => {
    const { recoveryPhraseUrl } = await import("@/lib/keys-vault");
    window.location.assign(await recoveryPhraseUrl(window.location.href));
};

/**
 * Goes to the vault's page that takes in an existing wallet's recovery
 * phrase. The words are typed there, never here.
 */
export const importWallet = async (): Promise<void> => {
    const { importWalletUrl } = await import("@/lib/keys-vault");
    window.location.assign(await importWalletUrl(window.location.href));
};
