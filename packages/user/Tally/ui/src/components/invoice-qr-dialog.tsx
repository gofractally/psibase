import { Copy, QrCode, Share2 } from "lucide-react";
import { QRCodeSVG } from "@/components/lazy-qr";

import { displayAmount } from "@/lib/amount";
import { isNamedAccount } from "@/lib/contacts";
import type { PayRequest } from "@/lib/graphql";
import { invoicePayUrl } from "@/lib/invoice-url";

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

export function InvoiceQrDialog({
    open,
    onOpenChange,
    request,
    symbol,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    request: PayRequest | null;
    symbol: string;
}) {
    const url = request ? invoicePayUrl(request) : "";

    const onCopy = async () => {
        try {
            await navigator.clipboard.writeText(url);
            toast.success("Invoice link copied.");
        } catch {
            toast.error(
                "Could not copy. Select the link and copy it manually.",
            );
        }
    };

    const onShare = async () => {
        try {
            await navigator.share({ title: "Tally invoice", url });
        } catch (error) {
            if (error instanceof Error && error.name === "AbortError") return;
            toast.error("Could not share. Copy the invoice link instead.");
        }
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="sm:max-w-md">
                <DialogHeader>
                    <DialogTitle className="flex items-center gap-2">
                        <QrCode className="size-4" />
                        Invoice QR
                    </DialogTitle>
                    <DialogDescription>
                        {request ? (
                            <>
                                {isNamedAccount(request.counterparty)
                                    ? `Share with ${request.counterparty} to pay`
                                    : "Anyone signed in with this link can review and pay"}{" "}
                                <span className="text-foreground font-medium">
                                    {displayAmount(request.remaining)} {symbol}
                                </span>
                                {request.memo ? ` · ${request.memo}` : ""}.
                            </>
                        ) : (
                            "Select an invoice to share."
                        )}
                    </DialogDescription>
                </DialogHeader>
                {request ? (
                    <div className="flex flex-col items-center gap-6">
                        <div className="bg-white p-4">
                            <QRCodeSVG
                                value={url}
                                size={QR_SIZE}
                                marginSize={0}
                                title="Invoice QR code"
                            />
                        </div>
                        <div className="flex w-full items-center space-x-2">
                            <div className="grid flex-1 gap-2">
                                <Label
                                    htmlFor="invoice-link"
                                    className="sr-only"
                                >
                                    Link
                                </Label>
                                <Input
                                    id="invoice-link"
                                    value={url}
                                    onFocus={(event) =>
                                        event.currentTarget.select()
                                    }
                                    readOnly
                                />
                            </div>
                            <Button
                                type="button"
                                size="sm"
                                className="px-3"
                                onClick={() => void onCopy()}
                            >
                                <span className="sr-only">Copy</span>
                                <Copy className="h-4 w-4" />
                            </Button>
                        </div>
                    </div>
                ) : null}
                <DialogFooter>
                    {url && typeof navigator.share === "function" && (
                        <Button type="button" onClick={onShare}>
                            <Share2 className="size-4" />
                            Share link
                        </Button>
                    )}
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
