import { useEffect, useState, type ComponentType } from "react";

import {
    ArrowLeft,
    ArrowLeftRight,
    Coins,
    Handshake,
    ReceiptText,
} from "lucide-react";

import { OfferRepayDialog } from "@/components/currency-deal-dialog";
import {
    SettleDebtPicker,
    type Debt,
} from "@/components/order-forms/settle-debt-picker";

import { TokenOrderForm } from "@/components/order-forms/token-order-form";
import { TwoWayRateForm } from "@/components/order-forms/two-way-rate-form";
import { useAssetMap } from "@/hooks/use-assets";
import { useFavorContacts } from "@/hooks/use-favor-contacts";
import { useFxOffers } from "@/hooks/use-favor-data";

import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";

type Step = "choose" | "two-way" | "settle" | "token" | "claims";

const CHOICES: {
    step: Exclude<Step, "choose">;
    title: string;
    description: string;
    icon: ComponentType<{ className?: string }>;
}[] = [
    {
        step: "two-way",
        title: "Offer a rate",
        description:
            "Swap between two IOUs at a rate you set, like AUD and USD. Both ways, or one way only.",
        icon: ArrowLeftRight,
    },

    {
        step: "settle",
        title: "Settle a debt in another asset",
        description:
            "Let someone pay what they owe you, or let yourself pay what you owe, in a different asset. Good for a quick deal.",
        icon: Handshake,
    },
    {
        step: "token",
        title: "Trade an IOU for tokens",
        description: "Buy or sell an IOU for tokens through your vault.",
        icon: Coins,
    },
    {
        step: "claims",
        title: "Buy claims",
        description:
            "Offer to buy other people's claims on anyone, at a fee or a discount you set.",
        icon: ReceiptText,
    },
];

const TITLES: Record<Step, string> = {
    choose: "Place an order",
    "two-way": "Offer a rate",

    settle: "Settle a debt",
    token: "IOU for tokens",
    claims: "Buy claims",
};

export function PlaceOrderDialog({
    open,
    onOpenChange,
    onBuyClaims,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    /** Hand off to the buy-claims offer dialog, which the page owns. */
    onBuyClaims: () => void;
}) {
    const { assets, symbolOf, precisionOf } = useAssetMap();
    const { label } = useFavorContacts("/trade");
    const { data: myOffers = [] } = useFxOffers();
    const [step, setStep] = useState<Step>("choose");
    const [debt, setDebt] = useState<Debt | null>(null);

    useEffect(() => {
        if (!open) setStep("choose");
    }, [open]);

    const done = () => onOpenChange(false);

    return (
        <>
            <Dialog open={open} onOpenChange={onOpenChange}>
                <DialogContent className="flex max-h-[90dvh] w-[calc(100vw-1.5rem)] flex-col overflow-y-auto sm:max-w-xl">
                    <DialogHeader className="pr-8">
                        {step !== "choose" ? (
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                className="text-muted-foreground -ml-2 w-fit gap-1.5"
                                onClick={() => setStep("choose")}
                            >
                                <ArrowLeft className="size-4" />
                                Back
                            </Button>
                        ) : null}
                        <DialogTitle>{TITLES[step]}</DialogTitle>
                        <DialogDescription
                            className={step === "choose" ? undefined : "sr-only"}
                        >
                            {step === "choose"
                                ? "What do you want to offer?"
                                : TITLES[step]}
                        </DialogDescription>
                    </DialogHeader>

                    {step === "choose" ? (
                        <div className="grid gap-3">
                            {CHOICES.map((choice) => (
                                <button
                                    key={choice.step}
                                    type="button"
                                    className="hover:bg-muted/40 flex items-start gap-3 rounded-xl border p-4 text-left transition-colors"
                                    onClick={() => {
                                        if (choice.step === "claims") {
                                            done();
                                            onBuyClaims();
                                            return;
                                        }
                                        setStep(choice.step);
                                    }}
                                >
                                    <choice.icon
                                        aria-hidden
                                        className="text-muted-foreground mt-0.5 size-5 shrink-0"
                                    />
                                    <span className="grid gap-1">
                                        <span className="font-medium">
                                            {choice.title}
                                        </span>
                                        <span className="text-muted-foreground text-sm">
                                            {choice.description}
                                        </span>
                                    </span>
                                </button>
                            ))}
                        </div>
                    ) : null}

                    {step === "two-way" ? (
                        <TwoWayRateForm
                            assets={assets}
                            precisionOf={precisionOf}
                            onDone={done}
                        />
                    ) : null}


                    {step === "settle" ? (
                        <SettleDebtPicker
                            onPick={(picked) => {
                                setDebt(picked);
                                done();
                            }}
                        />
                    ) : null}

                    {step === "token" ? (
                        <TokenOrderForm
                            assets={assets}
                            precisionOf={precisionOf}
                            onDone={done}
                        />
                    ) : null}
                </DialogContent>
            </Dialog>

            <OfferRepayDialog
                open={debt !== null}
                onOpenChange={(next) => {
                    if (!next) setDebt(null);
                }}
                counterparty={debt ? label(debt.counterparty) : ""}
                fromAsset={debt?.assetId ?? 0}
                fromSymbol={debt ? symbolOf(debt.assetId) : ""}
                fromPrecision={debt ? precisionOf(debt.assetId) : 0}
                owedRaw={debt?.owedRaw.toString() ?? "0"}
                assets={assets}
                precisionOf={precisionOf}
                policies={myOffers}
                posterIsCreditor={debt?.posterIsCreditor ?? false}
            />
        </>
    );
}
