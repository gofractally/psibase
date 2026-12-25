// THE FAUCET: the mining service (packages/user/Mining) pays people who
// mine in their browser from its own balance of the network's token. This
// block shows what that balance is and how many windows it pays, and lets
// the operator pay more into it from the producer's account, with one
// touch of the admin's: their passkey or, on a node whose admin is a secret
// key, the key, asked for once. Shown only on a network that has mining
// started.
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

import { useVaultTouch } from "../admin-login/use-vault-touch";
import { useConfig } from "../hooks/use-config";
import { useProducerStanding } from "../hooks/use-producer-standing";
import { wasCancelled } from "../lib/admin-login";
import { payMinerPot, readMinerPot } from "../lib/miner-pot";
import { potWords } from "../lib/miner-pot-words";
import { insteadOfBootstrap } from "../lib/producer-standing";
import { vaultAdmin } from "../lib/vault-admin";
import { vaultContentsKey } from "./service-secrets";

const vault = vaultAdmin();
const minerPotKey = ["mining", "pot"] as const;

const words = (e: unknown) => (e instanceof Error ? e.message : String(e));

export const MinerPotContent = () => {
    const client = useQueryClient();
    // How the payment is proven on this node: the admin's passkey, or the box that asks for the admin's secret key.
    const vaultTouch = useVaultTouch();
    const { data: pot } = useQuery({
        queryKey: minerPotKey,
        queryFn: async () => (await readMinerPot()) ?? null,
        refetchInterval: 5000,
    });
    const { data: nodeConfig } = useConfig();
    const { data: contents } = useQuery({
        queryKey: vaultContentsKey,
        queryFn: () => vault.contents(),
    });
    const { producer, standing } = useProducerStanding();
    const instead = insteadOfBootstrap(standing, producer);
    const [amount, setAmount] = useState("1000000");
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState("");

    if (!pot) return null;

    const pay = async () => {
        setBusy(true);
        setSaid("");
        try {
            await payMinerPot({
                producer: nodeConfig!.producer,
                amount,
                admin: vaultTouch,
                development: contents!.development,
                progress: setSaid,
            }).catch((e) => {
                if (wasCancelled(e))
                    throw new Error(vaultTouch.byKey ? "The secret key was not given: nothing was sent." : "The passkey was not touched: nothing was sent.");
                throw e;
            });
            setSaid("The pot is paid.");
            void client.invalidateQueries({ queryKey: minerPotKey });
        } catch (e) {
            setSaid(words(e));
        } finally {
            setBusy(false);
        }
    };

    return (
        <div className="space-y-4" data-testid="miner-pot">
            <div>
                <h3 className="text-lg font-semibold tracking-tight">Faucet</h3>
                <p className="text-muted-foreground text-sm">
                    People who open Mining are paid from the mining
                    service&apos;s pot. When it is empty, what they find
                    waits until it is paid again.
                </p>
            </div>
            <div className="grid max-w-xl gap-3 rounded-md border p-3">
                <p className="text-sm" data-testid="miner-pot-holds">
                    {potWords(pot)}
                </p>
                {instead ? (
                    <p className="text-sm" data-testid="miner-pot-instead">
                        {instead}
                    </p>
                ) : (
                    <>
                    <p className="text-muted-foreground text-xs">
                        Sent as your producer account
                        {nodeConfig?.producer ? ` (${nodeConfig.producer})` : ""},
                        which pays. The node&apos;s vault signs for that account{" "}
                        {vaultTouch.byKey ? "after you give your secret key, once." : "after you touch your passkey, once."}
                    </p>
                    <div className="grid gap-1">
                        <Label htmlFor="miner-pot-amount">
                            Amount{pot.tokenLabel ? ` (${pot.tokenLabel})` : ""}
                        </Label>
                        <Input
                            id="miner-pot-amount"
                            data-testid="miner-pot-amount"
                            value={amount}
                            onChange={(e) => setAmount(e.target.value)}
                        />
                    </div>
                    <div>
                        <Button
                            type="button"
                            size="sm"
                            disabled={busy || !nodeConfig?.producer || !contents}
                            data-testid="miner-pot-pay"
                            onClick={() => void pay()}
                        >
                            Pay the miner&apos;s pot
                        </Button>
                    </div>
                    </>
                )}
                {said && (
                    <p className="text-sm" data-testid="miner-pot-said">
                        {said}
                    </p>
                )}
            </div>
        </div>
    );
};
