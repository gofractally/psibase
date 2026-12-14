// The account's wallets: the one its vault derives, and any brought in by
// their recovery phrase. Choosing one opens it; bringing one in happens on
// the vault's page, where the words are typed.
import { useQuery } from "@tanstack/react-query";
import { Download } from "lucide-react";
import { useEffect, useState } from "react";

import { importWallet } from "@/slots";

import { Section } from "@/components/ui";

import {
    OWN_WALLET,
    currentWallet,
    listWallets,
    openImportedOnReturn,
    openWallet,
    walletLabel,
} from "@/lib/keys-vault";

import { Button } from "@shared/shadcn/ui/button";

export const WalletsSection = () => {
    const [error, setError] = useState("");
    const wallets = useQuery({
        queryKey: ["btc", "wallets"],
        queryFn: listWallets,
        staleTime: 30_000,
    });
    // Back from the vault with a wallet just brought in: open it.
    useEffect(() => {
        void openImportedOnReturn().catch(() => undefined);
    }, []);
    const open = currentWallet();
    return (
        <Section title="Wallets">
            <div
                role="radiogroup"
                aria-label="Wallet"
                className="divide-y rounded-2xl border"
            >
                {(wallets.data ?? [OWN_WALLET]).map((name) => {
                    const on = name === open;
                    return (
                        <label
                            key={name}
                            className="flex cursor-pointer items-center gap-3 px-4 py-3"
                        >
                            <input
                                type="radio"
                                name="wallet"
                                className="accent-[var(--net)]"
                                checked={on}
                                onChange={() => openWallet(name)}
                            />
                            <span className="min-w-0 flex-1">
                                <span className="block font-medium">
                                    {walletLabel(name)}
                                </span>
                                <span className="text-muted-foreground block text-sm">
                                    {name === OWN_WALLET
                                        ? "Made by your vault for this account."
                                        : "Brought in from its recovery phrase."}
                                </span>
                            </span>
                        </label>
                    );
                })}
            </div>
            <div className="mt-3 flex flex-wrap items-center gap-3">
                <Button
                    variant="outline"
                    className="h-9 rounded-xl"
                    data-testid="import-wallet"
                    onClick={() =>
                        void importWallet().catch((e) =>
                            setError(String(e?.message ?? e)),
                        )
                    }
                >
                    <Download className="size-3.5" />
                    Import a wallet
                </Button>
                <p className="text-muted-foreground min-w-0 flex-1 text-sm">
                    Have a wallet already? Its 12 to 24 words are entered on
                    the vault's page, never here.
                </p>
            </div>
            {error && <p className="text-destructive mt-2 text-sm">{error}</p>}
        </Section>
    );
};
