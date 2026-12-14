// Once a wallet has received anything, its owner is reminded to write down
// its recovery phrase until they have been to the vault's page that shows
// it. The phrase is the one way to these funds without this browser.
import { ShieldAlert } from "lucide-react";
import { useState } from "react";

import { showRecoveryPhrase } from "@/slots";

import { Notice } from "@/components/ui";

import { useWallet } from "@/hooks/use-wallet";

import { isMock } from "@/lib/keys-select";
import { OWN_WALLET, currentWallet } from "@/lib/keys-vault";

import { Button } from "@shared/shadcn/ui/button";

const key = (account: string) => `btcwallet.backup-seen.${account}`;

export const BackupReminder = () => {
    const { status, scan } = useWallet();
    const [hidden, setHidden] = useState(false);
    const account = status?.account;
    // An imported wallet came from a phrase its owner already has.
    if (isMock() || hidden || !account || currentWallet() !== OWN_WALLET) return null;
    if (!scan || scan.history.length === 0) return null;
    try {
        if (localStorage.getItem(key(account))) return null;
    } catch {
        return null;
    }
    return (
        <div className="px-5 pt-4" data-testid="backup-reminder">
            <Notice
                tone="warn"
                title="Write down your recovery phrase"
                action={
                    <div className="flex gap-2">
                        <Button
                            className="h-8 rounded-lg"
                            onClick={() => {
                                try {
                                    localStorage.setItem(key(account), "1");
                                } catch {
                                    // The reminder returns next visit.
                                }
                                void showRecoveryPhrase().catch(() => setHidden(true));
                            }}
                        >
                            Show it
                        </Button>
                        <Button
                            variant="ghost"
                            className="h-8 rounded-lg"
                            onClick={() => setHidden(true)}
                        >
                            Later
                        </Button>
                    </div>
                }
            >
                <ShieldAlert className="mr-1 inline size-4 align-[-3px]" />
                This wallet holds funds, and its keys live in this browser's
                vault. The 24 words are the way back to them if this browser
                is lost. The vault shows them after your passkey.
            </Notice>
        </div>
    );
};
