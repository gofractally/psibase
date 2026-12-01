import { Plus } from "lucide-react";
import { useMemo, useState } from "react";

import { QrCode } from "@/components/qr";
import {
    AddressText,
    CopyButton,
    NetworkBadge,
    Notice,
    Screen,
    Segmented,
} from "@/components/ui";

import { useWallet } from "@/hooks/use-wallet";
import { ACCOUNT_TYPES, type AccountType } from "@/lib/bitcoin/accounts";
import { buildBip21 } from "@/lib/bitcoin/address";
import { AmountError, parseBtc, parseSats } from "@/lib/bitcoin/format";
import { GAP_LIMIT } from "@/lib/bitcoin/scan";
import { loadReceiveIndex, saveReceiveIndex } from "@/lib/prefs";
import { unitLabel } from "@/lib/words";

import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

const ADDRESS_KINDS = (Object.keys(ACCOUNT_TYPES) as AccountType[]).map((value) => ({
    value,
    label: ACCOUNT_TYPES[value].label,
}));

export const Receive = () => {
    const { network, account, accountType, setAccountType, scan, searched, scanError, unit } =
        useWallet();
    const [amountText, setAmountText] = useState("");
    const [label, setLabel] = useState("");
    // Bumped by "New address" so the stored index is read again.
    const [, setVersion] = useState(0);

    // The first address never used, or a later one the user asked for. It
    // never runs further ahead than the gap limit, beyond which a payment
    // would not be found again by a scan.
    const firstUnused = scan?.nextReceiveIndex ?? 0;
    // An address needs only the public key: it is here before the wallet
    // has been searched, and moves on if the search finds it used.
    const ready = account !== undefined;
    const stored = account
        ? loadReceiveIndex(network.id, accountType, account.xpub)
        : 0;
    const last = firstUnused + GAP_LIMIT - 1;
    const index = Math.min(Math.max(firstUnused, stored), last);
    const address = ready ? account.address(0, index) : undefined;

    const amount = useMemo(() => {
        if (!amountText.trim()) return { sats: undefined, error: undefined };
        try {
            const sats =
                unit === "btc" ? parseBtc(amountText) : parseSats(amountText);
            return { sats, error: undefined };
        } catch (e) {
            return {
                sats: undefined,
                error: e instanceof AmountError ? e.message : "Enter an amount.",
            };
        }
    }, [amountText, unit]);

    const uri = address
        ? buildBip21({
              address: address.address,
              amount: amount.sats,
              label: label.trim() || undefined,
          })
        : "";
    const hasRequest = uri.includes("?");

    const newAddress = () => {
        if (!account || index >= last) return;
        saveReceiveIndex(network.id, accountType, account.xpub, index + 1);
        setVersion((v) => v + 1);
    };

    return (
        <Screen
            title="Receive"
            aside={<NetworkBadge network={network} />}
            lede={`Share this address to be paid in ${network.isTest ? `${network.name} test coins` : "bitcoin"}.`}
        >
            {address ? (
                <>
                    {scanError ? (
                        <Notice tone="warn">
                            The wallet could not check which addresses have
                            been used, so this one may not be fresh.
                        </Notice>
                    ) : (
                        !searched && (
                            <Notice tone="info">
                                Still checking which of your addresses have
                                been used. This one is yours and can be paid
                                to now.
                            </Notice>
                        )
                    )}
                    <div className="bg-card rounded-3xl border p-5 sm:p-6">
                        <div className="mx-auto w-full max-w-[17rem] overflow-hidden rounded-2xl bg-white p-1 shadow-sm">
                            <QrCode
                                value={uri}
                                label={`QR code for ${address.address}`}
                                className="block h-auto w-full"
                            />
                        </div>
                        <p
                            className="mt-5 text-center text-[15px] leading-relaxed"
                            data-testid="receive-address"
                        >
                            <AddressText
                                address={address.address}
                                className="justify-center"
                            />
                        </p>
                        <div className="mt-4 flex flex-col items-center gap-2">
                            <Segmented
                                label="Kind of address"
                                value={accountType}
                                onChange={setAccountType}
                                options={ADDRESS_KINDS}
                            />
                            <p className="text-muted-foreground max-w-sm text-center text-xs">
                                {network.isTest
                                    ? ACCOUNT_TYPES[accountType].hint.replace(/bc1/g, "tb1")
                                    : ACCOUNT_TYPES[accountType].hint}{" "}
                                Both kinds are this one wallet and share its
                                balance.
                            </p>
                        </div>
                        <div className="mt-5 flex flex-wrap justify-center gap-2">
                            <CopyButton
                                text={address.address}
                                label="Copy address"
                                copiedLabel="Address copied"
                            />
                            {hasRequest && (
                                <CopyButton
                                    text={uri}
                                    label="Copy payment link"
                                    copiedLabel="Link copied"
                                    variant="outline"
                                />
                            )}
                        </div>
                    </div>

                    <div className="grid gap-4 sm:grid-cols-2">
                        <div className="space-y-1.5">
                            <Label htmlFor="rcv-amount">
                                Amount{" "}
                                <span className="text-muted-foreground font-normal">
                                    (optional, {unitLabel(network, unit)})
                                </span>
                            </Label>
                            <Input
                                id="rcv-amount"
                                inputMode="decimal"
                                autoComplete="off"
                                placeholder={unit === "btc" ? "0.00" : "0"}
                                value={amountText}
                                onChange={(e) => setAmountText(e.target.value)}
                                aria-invalid={amount.error !== undefined}
                                aria-describedby="rcv-amount-error"
                                className="figures h-11 rounded-xl"
                            />
                            <p
                                id="rcv-amount-error"
                                className="text-destructive min-h-4 text-xs"
                            >
                                {amount.error}
                            </p>
                        </div>
                        <div className="space-y-1.5">
                            <Label htmlFor="rcv-label">
                                Label{" "}
                                <span className="text-muted-foreground font-normal">
                                    (optional)
                                </span>
                            </Label>
                            <Input
                                id="rcv-label"
                                autoComplete="off"
                                maxLength={80}
                                placeholder="What is it for?"
                                value={label}
                                onChange={(e) => setLabel(e.target.value)}
                                className="h-11 rounded-xl"
                            />
                        </div>
                    </div>

                    <div className="flex items-start justify-between gap-4 border-t pt-5">
                        <p className="text-muted-foreground text-sm leading-relaxed">
                            Each address is meant to be used once. After it
                            is paid, the wallet shows a new one; the old one
                            keeps working.
                        </p>
                        <Button
                            variant="outline"
                            className="h-10 shrink-0 rounded-xl px-3"
                            onClick={newAddress}
                            disabled={index >= last}
                            title={
                                index >= last
                                    ? "Use one of these addresses before making more"
                                    : undefined
                            }
                        >
                            <Plus className="size-4" />
                            New address
                        </Button>
                    </div>
                </>
            ) : (
                <div className="bg-card space-y-5 rounded-3xl border p-6" aria-busy>
                    <Skeleton className="mx-auto aspect-square w-full max-w-[17rem] rounded-2xl" />
                    <Skeleton className="mx-auto h-5 w-72 max-w-full" />
                    <Skeleton className="mx-auto h-10 w-40 rounded-xl" />
                </div>
            )}
        </Screen>
    );
};
