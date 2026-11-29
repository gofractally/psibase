import { Copy, UserPlus } from "lucide-react";
import { QRCodeSVG } from "qrcode.react";

import { useAssetMap } from "@/hooks/use-assets";
import { useConfirm } from "@/hooks/use-confirm";
import { useInvites } from "@/hooks/use-favor-data";
import { useDeleteInvite } from "@/hooks/use-favor-mutations";
import { displayAmount } from "@/lib/amount";
import {
    inviteClaimUrl,
    isPositiveAmount,
    recalledInviteToken,
} from "@/lib/invite";

import { Button } from "@shared/shadcn/ui/button";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import { toast } from "@shared/shadcn/ui/sonner";

const QR_SIZE = 224;

async function copyText(text: string) {
    if ("clipboard" in navigator) {
        await navigator.clipboard.writeText(text);
        toast.success("Copied to clipboard");
        return;
    }
    toast.error("Copy failed (needs a secure context)");
}

export function InviteShareDialog({
    inviteId,
    onClose,
}: {
    /** The invite to show. Null closes the dialog. */
    inviteId: number | null;
    onClose: () => void;
}) {
    const { symbolOf } = useAssetMap();
    const { data: invites = [] } = useInvites();
    const deleteInvite = useDeleteInvite();
    const { confirm, confirmDialog } = useConfirm();

    const invite =
        inviteId !== null ? invites.find((i) => i.id === inviteId) : undefined;
    const token = inviteId !== null ? recalledInviteToken(inviteId) : undefined;
    const url = token ? inviteClaimUrl(token) : undefined;

    const symbol = invite ? symbolOf(invite.assetId) : "";
    const hasDeposit = !!invite && isPositiveAmount(invite.deposit);
    const gifts = invite
        ? [
              isPositiveAmount(invite.limit)
                  ? `your credit line of ${displayAmount(invite.limit)} ${symbol}`
                  : null,
              hasDeposit
                  ? `a debt from you of ${displayAmount(invite.deposit)} ${symbol}`
                  : null,
          ].filter((g): g is string => g !== null)
        : [];

    const revoke = async () => {
        if (inviteId === null) return;
        const ok = await confirm({
            title: "Revoke this invite?",
            description: hasDeposit && !invite?.claimedBy
                ? "The link will stop working and the invite is deleted. Nothing has been booked yet, so there is nothing to undo."
                : "The link will stop working and the invite is deleted.",
            confirmLabel: "Revoke",
            cancelLabel: "Keep it",
            destructive: true,
        });
        if (!ok) return;
        await deleteInvite.mutateAsync({ inviteId });
        onClose();
    };

    return (
        <Dialog
            open={inviteId !== null}
            onOpenChange={(open) => {
                if (!open) onClose();
            }}
        >
            <DialogContent className="sm:max-w-md">
                <DialogHeader>
                    <DialogTitle className="flex items-center gap-2">
                        <UserPlus className="size-5" />
                        Invite
                    </DialogTitle>
                    <DialogDescription>
                        {url
                            ? `Anyone with this link, or who scans the code, can create an account if they need one and land in Favor with ${gifts.join(" and ") || "your invite"}.`
                            : "This invite's link was created on another device, so it can't be shown here. Revoke it to make a new one."}
                    </DialogDescription>
                </DialogHeader>
                {url && hasDeposit ? (
                    <p className="text-xs text-amber-800 dark:text-amber-300">
                        Treat this link like cash. Whoever claims it first is
                        owed the deposit, and nothing is booked until they do.
                        Revoke it before then and nothing happens.
                    </p>
                ) : null}
                {url ? (
                    <div className="flex flex-col items-center gap-5">
                        <div className="rounded-xl bg-white p-4 shadow-sm">
                            <QRCodeSVG
                                value={url}
                                size={QR_SIZE}
                                marginSize={0}
                                title="Invite QR code"
                            />
                        </div>
                        <div className="flex w-full items-center gap-2">
                            <Label htmlFor="invite-link" className="sr-only">
                                Link
                            </Label>
                            <Input
                                id="invite-link"
                                value={url}
                                readOnly
                                className="flex-1 font-mono text-xs"
                                onFocus={(e) => e.currentTarget.select()}
                            />
                            <Button
                                type="button"
                                size="sm"
                                className="px-3"
                                onClick={() => void copyText(url)}
                            >
                                <span className="sr-only">Copy</span>
                                <Copy className="size-4" />
                            </Button>
                        </div>
                    </div>
                ) : null}
                <DialogFooter className="sm:justify-between">
                    <Button
                        type="button"
                        variant="destructive"
                        disabled={deleteInvite.isPending}
                        onClick={() => void revoke()}
                    >
                        {deleteInvite.isPending ? "Revoking…" : "Revoke"}
                    </Button>
                    <Button type="button" variant="secondary" onClick={onClose}>
                        Close
                    </Button>
                </DialogFooter>
            </DialogContent>
            {confirmDialog}
        </Dialog>
    );
}
