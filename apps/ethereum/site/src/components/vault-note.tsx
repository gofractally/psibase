import { useSession } from "@/hooks/use-session";
import { VAULT_LOCKED, VAULT_NONE } from "@/lib/words";

import { OwnTab } from "@/components/ui";

/**
 * THE VAULT'S STATE, where there is something to say of it (it is locked,
 * the account has none on this device, it could not be asked), in the
 * plugin's words, and the way on. A vault is opened, or made, with the
 * account's passkey on the client's own screen, which opens in a tab of
 * its own (lib/vault-pages.ts); when the person comes back here the screen
 * asks the vault again. Where it could not be asked, the press asks again.
 */
export const VaultNote = ({ wallet, from, onAsk }: { wallet: { vault: number; vaultSaid: string }; from: string; onAsk: () => void }) => {
    const { account, vaultPages } = useSession();
    if (!account || !wallet.vaultSaid) return null;
    const passkey = wallet.vault === VAULT_LOCKED ? "Open it with your passkey" : wallet.vault === VAULT_NONE ? "Make it with your passkey" : undefined;
    return (
        <div className="note" role="status" data-testid="vault" data-state={wallet.vault}>
            <span data-testid="vault-said">{wallet.vaultSaid}</span>
            {passkey ? (
                <OwnTab href={vaultPages.open(account, from)} quiet testId="open-vault">
                    {passkey}
                </OwnTab>
            ) : (
                <button type="button" className="b q" onClick={onAsk} data-testid="ask-vault">
                    Ask again
                </button>
            )}
        </div>
    );
};
