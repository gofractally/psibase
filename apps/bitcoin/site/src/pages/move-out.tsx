import { useMemo, useState } from "react";
import { Link } from "react-router-dom";

import { Notice, PrimaryButton, Row, Screen, SecondaryButton, Section } from "@/components/ui";

import { useBridge } from "@/hooks/use-bridge";
import { useWallet } from "@/hooks/use-wallet";
import { AddressError, parseRecipient } from "@/lib/bitcoin/address";
import { AmountError, formatBtc, parseBtc } from "@/lib/bitcoin/format";
import { DEFAULT_MAX_FEE, bridgeNetworkName } from "@/lib/bridge";
import { bridgePlugin } from "@/lib/bridge-plugin";

import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

/**
 * MOVE BITCOIN OUT: the bridge pays bitcoin to an address, out of what it
 * holds for the account. The address is the wallet's own next receive
 * address unless the person writes another. One transaction on this
 * network, asked through the app's client plugin as the signed-in account.
 */
export const MoveOut = () => {
    const { status, network, account, scan } = useWallet();
    const bridge = useBridge();
    const state = bridge.overview?.bridge;
    const held = bridge.overview ? BigInt(bridge.overview.mine.held) : undefined;

    // The wallet's own next unused address, of the kind it receives with.
    const own = account?.address(0, scan?.nextReceiveIndex ?? 0).address;
    const [toText, setToText] = useState<string>();
    const [amountText, setAmountText] = useState("");
    const [feeText, setFeeText] = useState(formatBtc(DEFAULT_MAX_FEE));
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string>();
    const [done, setDone] = useState<string>();
    const to = toText ?? own ?? "";

    const recipient = useMemo((): { address?: string; error?: string } => {
        if (!to.trim()) return {};
        try {
            return { address: parseRecipient(to, network).address };
        } catch (e) {
            return { error: e instanceof AddressError ? e.message : "That is not a Bitcoin address." };
        }
    }, [to, network]);
    const sats = (text: string): { sats?: bigint; error?: string } => {
        if (!text.trim()) return {};
        try {
            return { sats: parseBtc(text) };
        } catch (e) {
            return { error: e instanceof AmountError ? e.message : "Enter an amount." };
        }
    };
    const amount = useMemo(() => {
        const a = sats(amountText);
        if (a.sats !== undefined && state && a.sats < BigInt(state.min_withdrawal))
            return { error: `The smallest amount the bridge pays out is ${formatBtc(BigInt(state.min_withdrawal))}.` };
        return a;
    }, [amountText, state]);
    const fee = useMemo(() => sats(feeText), [feeText]);
    const locked =
        amount.sats !== undefined && fee.sats !== undefined && state ? amount.sats + fee.sats + BigInt(state.service_fee) : undefined;
    const short = locked !== undefined && held !== undefined && locked > held;

    const ask = async () => {
        if (!recipient.address || amount.sats === undefined || fee.sats === undefined) return;
        setError(undefined);
        setBusy(true);
        try {
            setDone(
                await bridgePlugin().callAs(status?.account ?? null, "withdraw", {
                    address: recipient.address,
                    amount: amount.sats.toString(),
                    max_fee: fee.sats.toString(),
                }),
            );
            bridge.refresh();
        } catch (e) {
            setError(e instanceof Error ? e.message : String(e));
        } finally {
            setBusy(false);
        }
    };

    if (done)
        return (
            <Screen title="Asked for" back={{ to: "/bridge", label: "Bridge" }}>
                <div data-testid="move-out-done">
                    <Notice title={`${done}.`}>
                        The bridge pays in batches: two of its three signers sign each one, and then it is sent on Bitcoin. You
                        can follow it under &quot;In progress&quot;.
                    </Notice>
                </div>
                <SecondaryButton asChild className="w-full">
                    <Link to="/bridge">Back to the bridge</Link>
                </SecondaryButton>
            </Screen>
        );

    return (
        <Screen title="Move bitcoin out" back={{ to: "/bridge", label: "Bridge" }} lede="The bridge pays bitcoin to an address, out of what it holds for you on this network.">
            {!state || held === undefined ? (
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
                    <p className="text-sm" data-testid="move-out-held">
                        Held for you: <span className="figures font-semibold">{formatBtc(held)} BTC</span>
                    </p>
                    <div className="space-y-2">
                        <Label htmlFor="move-out-amount">Amount (BTC)</Label>
                        <Input
                            id="move-out-amount"
                            data-testid="move-out-amount"
                            inputMode="decimal"
                            autoComplete="off"
                            placeholder="0.001"
                            value={amountText}
                            onChange={(e) => setAmountText(e.target.value)}
                            aria-invalid={amount.error !== undefined || undefined}
                        />
                        {amount.error && <p className="text-destructive text-sm">{amount.error}</p>}
                    </div>
                    <div className="space-y-2">
                        <Label htmlFor="move-out-to">Pay to</Label>
                        <textarea
                            id="move-out-to"
                            data-testid="move-out-to"
                            rows={2}
                            spellCheck={false}
                            autoCapitalize="none"
                            autoCorrect="off"
                            autoComplete="off"
                            className="border-input bg-background w-full rounded-xl border px-3 py-2 font-mono text-sm"
                            value={to}
                            onChange={(e) => setToText(e.target.value)}
                            aria-invalid={recipient.error !== undefined || undefined}
                        />
                        {recipient.error ? (
                            <p className="text-destructive text-sm">{recipient.error}</p>
                        ) : (
                            <p className="text-muted-foreground text-sm" data-testid="move-out-to-says">
                                {own && to === own
                                    ? "Your own wallet: its next unused address."
                                    : "An address you wrote. Make sure it is right: a payment on Bitcoin cannot be called back."}
                            </p>
                        )}
                    </div>
                    <div className="space-y-2">
                        <Label htmlFor="move-out-fee">The most you will pay in network fees (BTC)</Label>
                        <Input
                            id="move-out-fee"
                            data-testid="move-out-fee"
                            inputMode="decimal"
                            autoComplete="off"
                            value={feeText}
                            onChange={(e) => setFeeText(e.target.value)}
                            aria-invalid={fee.error !== undefined || undefined}
                        />
                        {fee.error && <p className="text-destructive text-sm">{fee.error}</p>}
                    </div>

                    <Section title="What is set aside">
                        <div className="divide-y">
                            <Row label="Amount paid on Bitcoin">{amount.sats !== undefined ? formatBtc(amount.sats) : "—"}</Row>
                            <Row label="Network fee, at most">{fee.sats !== undefined ? formatBtc(fee.sats) : "—"}</Row>
                            <Row label="Bridge's service fee">{formatBtc(BigInt(state.service_fee))}</Row>
                            <Row label="Set aside until it is paid" strong>
                                {locked !== undefined ? formatBtc(locked) : "—"}
                            </Row>
                        </div>
                        <p className="text-muted-foreground mt-2 text-sm">
                            What is not used of the network fee comes back to what the bridge holds for you. Until the bridge
                            puts it in a batch, you can cancel.
                        </p>
                    </Section>

                    {short && (
                        <Notice tone="warn" title="That is more than the bridge holds for you">
                            You have {formatBtc(held)} there, and this sets aside {formatBtc(locked)}.
                        </Notice>
                    )}
                    {error && (
                        <Notice tone="error" title="The bridge did not take it">
                            {error}
                        </Notice>
                    )}
                    <PrimaryButton
                        className="w-full"
                        onClick={ask}
                        disabled={busy || short || !recipient.address || amount.sats === undefined || fee.sats === undefined}
                        data-testid="move-out-ask"
                    >
                        {busy ? "Asking the bridge…" : "Move bitcoin out"}
                    </PrimaryButton>
                </>
            )}
        </Screen>
    );
};
