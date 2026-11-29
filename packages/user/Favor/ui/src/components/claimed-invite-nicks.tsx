import { useMemo, useState } from "react";
import { UserPlus } from "lucide-react";

import { NicknameContactField } from "@/components/nickname-contact-field";
import { useFavorContacts } from "@/hooks/use-favor-contacts";
import { useInvites } from "@/hooks/use-favor-data";
import { useDeleteInvite } from "@/hooks/use-favor-mutations";
import { useSaveContact } from "@/hooks/use-save-contact";
import { inviteClaimedBy } from "@/lib/contacts";

import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";

/**
 * One card per claimed invite. Finishing a card (nickname or skip) removes the
 * invite row, which refunds the invite fee. The credit line and any deposit
 * were booked at the claim, so they stay.
 */
export function ClaimedInviteNicks({
    returnPath,
    compact = false,
}: {
    returnPath: string;
    compact?: boolean;
}) {
    const { data: invites = [] } = useInvites();
    const { isContact, hasReadPermission, isLoading } =
        useFavorContacts(returnPath);
    const saveContact = useSaveContact(returnPath);
    const deleteInvite = useDeleteInvite("Invite removed");
    const [nicks, setNicks] = useState<Record<number, string>>({});

    const claimed = useMemo(
        () => invites.filter((row) => inviteClaimedBy(row)),
        [invites],
    );

    if (isLoading || claimed.length === 0) return null;

    const busy = saveContact.isPending || deleteInvite.isPending;

    return (
        <div className="space-y-3">
            {claimed.map((row) => {
                const who = inviteClaimedBy(row)!;
                const known = hasReadPermission && isContact(who);
                const nick = nicks[row.id] ?? "";
                return (
                    <Card key={row.id}>
                        <CardHeader className={compact ? "pb-2" : undefined}>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <UserPlus className="size-4" />
                                {who} claimed your invite
                            </CardTitle>
                            <CardDescription>
                                {known
                                    ? "They are in your balances."
                                    : "Nickname them to add them to Payees. Skip if you do not need them as a contact."}
                            </CardDescription>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            {known ? null : (
                                <NicknameContactField
                                    account={who}
                                    value={nick}
                                    onChange={(v) =>
                                        setNicks((prev) => ({
                                            ...prev,
                                            [row.id]: v,
                                        }))
                                    }
                                    disabled={busy}
                                    id={`claimed-nick-${row.id}`}
                                />
                            )}
                            <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                                <Button
                                    type="button"
                                    variant="outline"
                                    disabled={busy}
                                    onClick={() =>
                                        deleteInvite.mutate({
                                            inviteId: row.id,
                                        })
                                    }
                                >
                                    {known ? "Dismiss" : "Skip"}
                                </Button>
                                {known ? null : (
                                    <Button
                                        type="button"
                                        disabled={busy || !nick.trim()}
                                        onClick={() => {
                                            void saveContact
                                                .mutateAsync({
                                                    account: who,
                                                    nickname: nick,
                                                })
                                                .then(() =>
                                                    deleteInvite.mutate({
                                                        inviteId: row.id,
                                                    }),
                                                )
                                                .catch(() => undefined);
                                        }}
                                    >
                                        {saveContact.isPending
                                            ? "Saving…"
                                            : "Add contact"}
                                    </Button>
                                )}
                            </div>
                        </CardContent>
                    </Card>
                );
            })}
        </div>
    );
}
