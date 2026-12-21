import { Copy, Plus, QrCode, Share2 } from "lucide-react";
import { useEffect, useState } from "react";

import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
    DialogTrigger,
} from "@/components/ui/dialog";

import { AccountSuggestions } from "@/components/account-suggestions";
import { QRCodeSVG } from "@/components/lazy-qr";

import { useConfirm } from "@/hooks/use-confirm";
import {
    type ExpenseGroup,
    type useGroupAction,
    useGroupInviteCost,
} from "@/hooks/use-expense-groups";
import { inviteClaimUrl, recalledInviteToken } from "@/lib/invite";

import { zAccountNumber } from "@shared/lib/schemas/account";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { toast } from "@shared/shadcn/ui/sonner";

type Cost = ReturnType<typeof useGroupInviteCost>;
type Actions = ReturnType<typeof useGroupAction>;
export type MemberInput = { invite: boolean; value: string };
const muted = "text-muted-foreground text-sm";

export function memberError(accounts: string[], labels: string[]) {
    const names = accounts.filter(Boolean);
    if (names.some((name) => !zAccountNumber.safeParse(name).success))
        return "Enter a valid account name or choose Personal invite.";
    if (new Set(names).size !== names.length)
        return "Each account can only appear once.";
    if (labels.some((label) => new TextEncoder().encode(label).length > 40))
        return "Use at most 40 UTF-8 bytes per invite label.";
    const keys = labels.filter(Boolean).map((label) => label.toLowerCase());
    if (new Set(keys).size !== keys.length)
        return "Give each invite a unique label, ignoring case.";
}

export function MemberField({
    member,
    index,
    onChange,
}: {
    member: MemberInput;
    index: number;
    onChange: (member: MemberInput) => void;
}) {
    return (
        <div className="grid min-w-0 flex-1 gap-2 sm:grid-cols-[10rem_1fr]">
            <select
                className="bg-background h-10 rounded-md border px-2 text-sm"
                aria-label={`Member ${index} type`}
                value={member.invite ? "invite" : "account"}
                onChange={(e) =>
                    onChange({ invite: e.target.value === "invite", value: "" })
                }
            >
                <option value="account">Account</option>
                <option value="invite">Personal invite</option>
            </select>
            <Input
                required
                list={member.invite ? undefined : "group-contacts"}
                aria-label={`${member.invite ? "Invite label" : "Account name"} for member ${index}`}
                spellCheck={false}
                autoCapitalize={member.invite ? "words" : "none"}
                placeholder={
                    member.invite ? "Label, e.g. James" : "Account name"
                }
                value={member.value}
                onChange={(e) => onChange({ ...member, value: e.target.value })}
            />
        </div>
    );
}

function price(unit: string, count: number) {
    const decimals = unit.split(".")[1]?.length ?? 0;
    const total = (BigInt(unit.replace(".", "")) * BigInt(count))
        .toString()
        .padStart(decimals + 1, "0");
    return decimals
        ? `${total.slice(0, -decimals)}.${total.slice(-decimals)}`
        : total;
}

export function InviteCost({ cost, count }: { cost: Cost; count: number }) {
    return (
        <div
            role="status"
            className="bg-muted/60 space-y-1 rounded-lg p-3 text-sm"
        >
            {cost.isError ? (
                <p>
                    Invite cost unavailable.{" "}
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => void cost.refetch()}
                    >
                        Retry
                    </Button>
                </p>
            ) : cost.isPending ? (
                "Checking invite cost…"
            ) : (
                <p className="font-medium tabular-nums">
                    {count} × {cost.data} per link · {price(cost.data, count)}{" "}
                    system tokens total
                </p>
            )}
            <p className={muted}>
                One single-use link per person. Labels are visible to the group.
                No credit line or deposit.
            </p>
        </div>
    );
}

export function PrivateLink({
    label,
    token,
}: {
    label: string;
    token: string;
}) {
    const url = inviteClaimUrl(token);
    async function copy() {
        try {
            await navigator.clipboard.writeText(url);
            toast.success("Private link copied.");
        } catch {
            toast.error("Select the link and copy it manually.");
        }
    }
    async function share() {
        try {
            await navigator.share({ title: "Private Tally invitation", url });
        } catch (error) {
            if (error instanceof Error && error.name === "AbortError") return;
            toast.error("Could not share. Copy the link instead.");
        }
    }
    return (
        <Dialog>
            <DialogTrigger asChild>
                <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    aria-label={`Private link and QR for ${label}`}
                >
                    <QrCode /> Link & QR
                </Button>
            </DialogTrigger>
            <DialogContent className="sm:max-w-md">
                <DialogHeader>
                    <DialogTitle className="break-words">
                        Invite {label}
                    </DialogTitle>
                    <DialogDescription>
                        Anyone with this link or QR code can claim this seat
                        once and see group expenses. Share only with the
                        intended person.
                    </DialogDescription>
                </DialogHeader>
                <div className="mx-auto max-w-full rounded-lg bg-white p-4">
                    <QRCodeSVG
                        value={url}
                        size={224}
                        className="h-auto max-w-full"
                    />
                </div>
                <Input
                    aria-label="Private invitation link"
                    value={url}
                    readOnly
                    onFocus={(e) => e.currentTarget.select()}
                />
                <div className="flex flex-wrap justify-end gap-2">
                    <Button type="button" onClick={copy}>
                        <Copy /> Copy link
                    </Button>
                    {typeof navigator.share === "function" && (
                        <Button type="button" variant="outline" onClick={share}>
                            <Share2 /> Share
                        </Button>
                    )}
                </div>
            </DialogContent>
        </Dialog>
    );
}

export function GroupInvites({
    group,
    actions,
    locked,
}: {
    group: ExpenseGroup;
    actions: Actions;
    locked: boolean;
}) {
    const { id, revision, members, seats } = group;
    const active = !group.cancelled && !group.finalized;
    const [member, setMember] = useState<MemberInput | null>(null);
    const { confirm, confirmDialog } = useConfirm();
    const { run, busy, forget, created } = actions;
    const pending = seats.some((s) => !s.claimed);
    const cost = useGroupInviteCost(active && (pending || !!member?.invite));
    const disabled = locked || busy;
    const value = member?.value.trim() ?? "";
    const error = member?.invite
        ? memberError([], [...seats.map((s) => s.label), value])
        : (memberError([value], []) ??
          (members.includes(value) ? "Already in this group." : undefined));
    const canAdd =
        !disabled && value && !error && (!member?.invite || cost.isSuccess);
    const [now, setNow] = useState(() => Date.now());
    useEffect(() => {
        for (const seat of seats) {
            if (
                seat.inviteId !== null &&
                (seat.claimed || (seat.expiry > 0 && seat.expiry * 1000 <= now))
            )
                forget(seat.inviteId);
        }
        const next = Math.min(
            ...seats
                .filter((s) => !s.claimed && s.expiry * 1000 > now)
                .map((s) => s.expiry * 1000),
        );
        if (!Number.isFinite(next)) return;
        const timer = window.setTimeout(
            () => setNow(Date.now()),
            Math.min(next - Date.now(), 2147483647),
        );
        return () => window.clearTimeout(timer);
    }, [seats, now, forget]);

    async function revoke(seat: ExpenseGroup["seats"][number]) {
        if (disabled || seat.inviteId === null) return;
        if (
            !(await confirm({
                title: seat.claimed
                    ? "Reclaim unused resources?"
                    : `Revoke the link for ${seat.label}?`,
                description: seat.claimed
                    ? "This closes the used invitation. The member and their shares won’t change."
                    : "The link will stop working. The pending seat and its shares stay in the group. You can issue a new link later.",
                confirmLabel: seat.claimed ? "Reclaim" : "Revoke link",
                destructive: !seat.claimed,
            }))
        )
            return;
        if (await run("revokeGroupInvite", id, revision, seat.index)) {
            forget(seat.inviteId);
            toast.success(
                seat.claimed
                    ? "Unused resources reclaimed."
                    : "Link revoked. Seat kept.",
            );
        }
    }
    async function renew(seat: ExpenseGroup["seats"][number]) {
        if (disabled || seat.claimed || !cost.isSuccess) return;
        if (
            !(await confirm({
                title: `Renew the link for ${seat.label}?`,
                description: `The new single-use link costs ${cost.data} system tokens. Any previous link will stop working. The seat and shares stay the same.`,
                confirmLabel: "Renew link",
            }))
        )
            return;
        if (await run("renewGroupInvite", id, revision, seat.index)) {
            if (seat.inviteId !== null) forget(seat.inviteId);
            toast.success("New private link ready.");
        }
    }
    return (
        <>
            {active &&
                members.length < 16 &&
                (member ? (
                    <form
                        className="space-y-3 border-t pt-3"
                        onSubmit={async (e) => {
                            e.preventDefault();
                            if (!canAdd) return;
                            if (
                                await run(
                                    member.invite
                                        ? "addGroupInvite"
                                        : "addGroupMember",
                                    id,
                                    revision,
                                    value,
                                )
                            ) {
                                setMember(null);
                                toast.success(
                                    member.invite
                                        ? "Private invitation created."
                                        : "Member added.",
                                );
                            }
                        }}
                    >
                        <fieldset
                            disabled={disabled}
                            className="min-w-0 space-y-3"
                        >
                            <legend className="text-sm font-medium">
                                Add a member
                            </legend>
                            <AccountSuggestions id="group-contacts" />
                            <MemberField
                                member={member}
                                index={members.length + 1}
                                onChange={setMember}
                            />
                            {error && (
                                <p
                                    role="alert"
                                    className="text-destructive text-sm"
                                >
                                    {error}
                                </p>
                            )}
                            {member.invite ? (
                                <InviteCost cost={cost} count={1} />
                            ) : (
                                <p className={muted}>
                                    Check the account name. This member will see
                                    all group expenses.
                                </p>
                            )}
                            <div className="flex justify-end gap-2">
                                <Button
                                    type="button"
                                    variant="ghost"
                                    onClick={() => setMember(null)}
                                >
                                    Cancel
                                </Button>
                                <Button disabled={!canAdd}>
                                    {member.invite
                                        ? "Create invite"
                                        : "Add account"}
                                </Button>
                            </div>
                        </fieldset>
                    </form>
                ) : (
                    <Button
                        variant="outline"
                        size="sm"
                        disabled={disabled}
                        onClick={() => setMember({ invite: false, value: "" })}
                    >
                        <Plus /> Add member
                    </Button>
                ))}
            {seats.length > 0 && (
                <div className="space-y-3 border-t pt-4">
                    <h3 className="text-sm font-semibold">
                        Personal invitations
                    </h3>
                    {active && pending && !member?.invite && (
                        <InviteCost cost={cost} count={1} />
                    )}
                    {seats.map((seat) => {
                        const { index, label, claimed, expiry, inviteId } =
                            seat;
                        const expired = expiry > 0 && expiry * 1000 <= now;
                        const shareable =
                            active && !claimed && !expired && inviteId !== null;
                        const token = shareable
                            ? (created.find(
                                  (link) => link.inviteId === inviteId,
                              )?.inviteToken ?? recalledInviteToken(inviteId))
                            : undefined;
                        return (
                            <div
                                key={index}
                                className="flex flex-wrap items-center justify-between gap-3 border-t pt-3 text-sm"
                            >
                                <div className="min-w-0 space-y-1">
                                    <p className="font-medium">{label}</p>
                                    <p className={muted}>
                                        {claimed
                                            ? `Claimed by ${members[index]}`
                                            : inviteId === null
                                              ? "Pending · No active link"
                                              : expiry
                                                ? `${expired ? "Expired" : "Expires"} ${new Date(expiry * 1000).toLocaleString()}`
                                                : "Pending · No expiry listed"}
                                    </p>
                                    {shareable && !token && (
                                        <p className={muted}>
                                            Link not saved on this device. Renew
                                            to replace it.
                                        </p>
                                    )}
                                </div>
                                <div className="flex flex-wrap gap-2">
                                    {token && (
                                        <PrivateLink
                                            key={inviteId}
                                            label={label}
                                            token={token}
                                        />
                                    )}
                                    {active && !claimed && (
                                        <Button
                                            variant="outline"
                                            size="sm"
                                            disabled={
                                                disabled || !cost.isSuccess
                                            }
                                            onClick={() => void renew(seat)}
                                        >
                                            Renew link
                                        </Button>
                                    )}
                                    {inviteId !== null && (
                                        <Button
                                            variant="ghost"
                                            size="sm"
                                            disabled={disabled}
                                            onClick={() => void revoke(seat)}
                                        >
                                            {claimed
                                                ? "Reclaim unused resources"
                                                : "Revoke link"}
                                        </Button>
                                    )}
                                </div>
                            </div>
                        );
                    })}
                </div>
            )}
            {confirmDialog}
        </>
    );
}
