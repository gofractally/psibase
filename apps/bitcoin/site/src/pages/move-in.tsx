import { useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";

import { AddressText, CopyButton, Notice, PrimaryButton, Row, Screen, Section } from "@/components/ui";

import { useBridge } from "@/hooks/use-bridge";
import { useWallet } from "@/hooks/use-wallet";
import { AmountError, formatBtc, parseBtc } from "@/lib/bitcoin/format";
import { BRIDGE_UNIT, bridgeNetworkName, depositCredit, depositFeeText } from "@/lib/bridge";
import { bridgePlugin } from "@/lib/bridge-plugin";
import { dateText } from "@/lib/words";

import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

import type { ToBridge } from "./send";

/**
 * MOVE BITCOIN IN: a deposit is a payment from the wallet to the account's
 * own deposit address at the bridge. This screen gets that address (asking
 * the bridge for one the first time: one transaction on this network) and
 * hands the payment to the wallet's Send screen, filled in.
 */
export const MoveIn = () => {
    const { status, network } = useWallet();
    const bridge = useBridge();
    const navigate = useNavigate();
    const state = bridge.overview?.bridge;
    const have = bridge.overview?.mine.addresses[0]?.address;
    const [amountText, setAmountText] = useState("");
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string>();

    const amount = useMemo((): { sats?: bigint; error?: string } => {
        if (!amountText.trim() || !state) return {};
        try {
            const sats = parseBtc(amountText);
            if (sats < state.minDeposit)
                return { error: `The smallest amount the bridge takes is ${formatBtc(state.minDeposit)}.` };
            return { sats };
        } catch (e) {
            return { error: e instanceof AmountError ? e.message : "Enter an amount." };
        }
    }, [amountText, state]);

    const go = async () => {
        if (!state || amount.sats === undefined) return;
        setError(undefined);
        setBusy(true);
        try {
            // The newest address the account has, or a new one (one transaction).
            const address = have ?? (await bridgePlugin().callAs(status?.account ?? null, "deposit_address", {}));
            const to: ToBridge = { bridge: true, address, sats: amount.sats.toString(), required: state.required };
            navigate("/send", { state: to });
        } catch (e) {
            setError(e instanceof Error ? e.message : String(e));
        } finally {
            setBusy(false);
        }
    };

    return (
        <Screen title="Move bitcoin in" back={{ to: "/bridge", label: "Bridge" }} lede="Pay bitcoin from your wallet to the bridge. It holds the same amount for you on this network, as a token you can use here.">
            {!state ? (
                <p className="text-muted-foreground text-sm">Reading the bridge…</p>
            ) : !state.ready ? (
                <Notice>The bridge is not set up on this network yet.</Notice>
            ) : !bridge.sameNetwork ? (
                <Notice tone="warn" title={`Switch the wallet to ${bridgeNetworkName(state.network)} first`}>
                    This network&apos;s bridge holds its bitcoin on {bridgeNetworkName(state.network)}. Your wallet is looking
                    at {network.name}.
                </Notice>
            ) : (
                <>
                    <div className="space-y-2">
                        <Label htmlFor="move-in-amount">Amount ({network.unit})</Label>
                        <Input
                            id="move-in-amount"
                            data-testid="move-in-amount"
                            inputMode="decimal"
                            autoComplete="off"
                            placeholder="0.001"
                            value={amountText}
                            onChange={(e) => setAmountText(e.target.value)}
                            aria-invalid={amount.error !== undefined || undefined}
                        />
                        {amount.error && <p className="text-destructive text-sm">{amount.error}</p>}
                    </div>

                    <Section title="What happens">
                        <div className="divide-y">
                            <Row label="Paid from">Your wallet, signed by your vault</Row>
                            <Row label="Paid to">
                                {have ? (
                                    <span className="inline-flex items-start gap-1 text-left" data-testid="deposit-address">
                                        <AddressText address={have} className="text-[13px]" />
                                        <CopyButton text={have} label="Copy your deposit address" iconOnly variant="ghost" />
                                    </span>
                                ) : (
                                    "Your deposit address at the bridge (made when you continue)"
                                )}
                            </Row>
                            <Row label="Counts after">
                                {state.required} confirmation{state.required === 1 ? "" : "s"} on Bitcoin
                            </Row>
                            <Row label="Bridge fee">{depositFeeText(state, dateText)}</Row>
                            <Row label="Network fee, paid ahead">
                                <span data-testid="move-in-coin-cost">{formatBtc(state.coinCost)}</span>
                            </Row>
                            <Row label="Held for you afterwards" strong>
                                <span data-testid="move-in-credited">
                                    {amount.sats !== undefined ? `${formatBtc(depositCredit(state, amount.sats))} ${BRIDGE_UNIT}` : "—"}
                                </span>
                            </Row>
                        </div>
                        <p className="text-muted-foreground mt-2 text-sm">
                            The deposit address is yours alone: whatever is paid to it is held for your account and for
                            nobody else. Three signers hold the bitcoin; two of them must sign to move it. The network
                            fee paid ahead is Bitcoin&apos;s fee for spending this deposit when the bridge pays bitcoin out.
                        </p>
                    </Section>

                    {error && (
                        <Notice tone="error" title="Could not continue">
                            {error}
                        </Notice>
                    )}
                    <PrimaryButton className="w-full" onClick={go} disabled={busy || amount.sats === undefined} data-testid="move-in-continue">
                        {busy ? "Getting your deposit address…" : "Continue to the payment"}
                    </PrimaryButton>
                </>
            )}
        </Screen>
    );
};
