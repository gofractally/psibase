import { Copy, UserPlus } from "lucide-react";
import { QRCodeSVG } from "@/components/lazy-qr";

import { useAssetMap } from "@/hooks/use-assets";
import { useConfirm } from "@/hooks/use-confirm";
import { useInvites } from "@/hooks/use-tally-data";
import { useDeleteInvite } from "@/hooks/use-tally-mutations";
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
} from "@/components/ui/dialog";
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
    const hasCredit = !!invite && isPositiveAmount(invite.limit);

    const revoke = async () => {
        if (inviteId === null) return;
        const ok = await confirm({
            title: "Revoke this invite?",
            description:
                hasDeposit && !invite?.claimedBy
                    ? "The link will stop working. No one has claimed it, so the expense won’t be recorded."
                    : "The link will stop working and the invite will be deleted.",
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
                        Share invite
                    </DialogTitle>
                    <DialogDescription>
                        {url
                            ? "Share privately. Anyone with this link or QR code can claim the invite, but only once."
                            : "This device doesn’t have the link. Revoke the invite to make a new one."}
                        {url && hasCredit
                            ? ` You’re offering them up to ${displayAmount(invite.limit)} ${symbol} in credit.`
                            : null}
                    </DialogDescription>
                </DialogHeader>
                {url && hasDeposit ? (
                    <p className="text-xs text-amber-800 dark:text-amber-300">
                        You’ll owe the first person to claim it{" "}
                        {displayAmount(invite.deposit)} {symbol} for the expense.
                        Revoke the invite before it’s claimed to cancel.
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
