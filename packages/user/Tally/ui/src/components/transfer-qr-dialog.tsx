import { Copy, QrCode } from "lucide-react";
import { QRCodeSVG } from "@/components/lazy-qr";

import { displayAmount } from "@/lib/amount";

import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import { toast } from "@shared/shadcn/ui/sonner";

const QR_SIZE = 224;

export function TransferQrDialog({
    open,
    onOpenChange,
    url,
    payee,
    amount,
    symbol,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    url: string | null;
    payee: string;
    amount: string;
    symbol: string;
}) {
    const onCopy = async () => {
        if (!url) return;
        try {
            await navigator.clipboard.writeText(url);
            toast("Payment link copied.");
        } catch {
            toast("Tap the link to select it, then copy it manually.");
        }
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="grid-cols-1 p-4 sm:max-w-md sm:p-6">
                <DialogHeader className="pr-6 text-left">
                    <DialogTitle className="flex items-center gap-2">
                        <QrCode className="size-4" />
                        Payment QR code
                    </DialogTitle>
                    <DialogDescription className="[overflow-wrap:anywhere]">
                        {url ? (
                            <>
                                Scan or open the link to start a payment of{" "}
                                <span className="text-foreground font-medium">
                                    {displayAmount(amount)} {symbol}
                                </span>{" "}
                                to{" "}
                                <span className="text-foreground font-mono">
                                    {payee}
                                </span>
                                . The sender reviews it before paying.
                            </>
                        ) : (
                            "Enter a recipient, an amount and a currency."
                        )}
                    </DialogDescription>
                </DialogHeader>
                {url ? (
                    <div className="flex min-w-0 flex-col items-center gap-4">
                        <div className="max-w-full bg-white p-4">
                            <QRCodeSVG
                                value={url}
                                size={QR_SIZE}
                                marginSize={0}
                                className="h-auto max-w-full"
                                title="Payment QR code"
                            />
                        </div>
                        <div className="flex w-full items-center space-x-2">
                            <div className="grid min-w-0 flex-1 gap-2">
                                <Label
                                    htmlFor="transfer-link"
                                    className="sr-only"
                                >
                                    Payment link
                                </Label>
                                <Input
                                    id="transfer-link"
                                    value={url}
                                    readOnly
                                    onFocus={(e) => e.currentTarget.select()}
                                />
                            </div>
                            <Button
                                type="button"
                                size="sm"
                                className="min-h-11 min-w-11 sm:min-h-9 sm:min-w-9"
                                onClick={() => void onCopy()}
                            >
                                <span className="sr-only">
                                    Copy payment link
                                </span>
                                <Copy className="size-4" />
                            </Button>
                        </div>
                    </div>
                ) : null}
                <DialogFooter>
                    <Button
                        type="button"
                        variant="secondary"
                        onClick={() => onOpenChange(false)}
                    >
                        Close
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}
