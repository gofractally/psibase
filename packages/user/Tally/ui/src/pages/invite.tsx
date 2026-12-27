import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
    AlarmClockMinus,
    LoaderCircle,
    TicketCheck,
    TriangleAlert,
    Users,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
    Link,
    Navigate,
    useLocation,
    useNavigate,
    useSearchParams,
} from "react-router-dom";
import { z } from "zod";

import { QueryError } from "@/components/query-error";
import { ReciprocateLineForm } from "@/components/reciprocate-line-form";

import { useAssetMap } from "@/hooks/use-assets";
import { useCreditLines } from "@/hooks/use-tally-data";
import { displayAmount } from "@/lib/amount";
import { inviteClaimedBy } from "@/lib/contacts";
import { type TallyInvite, fetchInvite, tallyAuthorized } from "@/lib/graphql";
import {
    type PendingReciprocal,
    forgetPendingReciprocal,
    importInviteToken,
    isPositiveAmount,
    peekPendingReciprocal,
    rejectActiveInvite,
    rememberPendingReciprocal,
} from "@/lib/invite";

import {
    queryCurrentUser,
    useCurrentUser,
} from "@shared/hooks/use-current-user";
import { graphql } from "@shared/lib/graphql";
import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";
import QueryKey from "@shared/lib/query-keys";
import { supervisor } from "@shared/lib/supervisor";
import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";
import { toast } from "@shared/shadcn/ui/sonner";

const cardClass = "mx-auto mt-4 w-full max-w-sm [overflow-wrap:anywhere]";

const groupInvite = z.object({
    groupId: z.number().int().positive(),
    index: z.number().int().min(0).max(15),
    name: z.string(),
    inviter: z.string(),
    expiry: z.number().int(),
    claimed: z.boolean(),
});

type GroupInvite = z.infer<typeof groupInvite>;

async function fetchInvitation(id: number) {
    const credit = await fetchInvite(id);
    if (credit) return credit;

    const data = await graphql<{ groupInvite: unknown }>(
        `{ groupInvite(id: ${id}) { groupId index name inviter expiry claimed } }`,
    );
    return groupInvite.nullable().parse(data.groupInvite);
}

function isExpired(row: TallyInvite | GroupInvite) {
    return row.expiry > 0 && row.expiry * 1000 <= Date.now();
}

function isClaimed(row: TallyInvite | GroupInvite) {
    return "groupId" in row ? row.claimed : !!inviteClaimedBy(row);
}

function termsFromInvite(row: {
    inviter: string;
    assetId: number;
    limit: string;
    depleteOnDebit: boolean;
    deposit: string;
}): PendingReciprocal {
    return {
        inviter: row.inviter,
        assetId: row.assetId,
        limit: row.limit,
        depleteOnDebit: row.depleteOnDebit,
        deposit: row.deposit,
    };
}

export function InvitePage() {
    const [searchParams] = useSearchParams();
    const token = searchParams.get("token");
    const groupId = Number(searchParams.get("group"));
    const index = Number(searchParams.get("seat"));
    if (
        !token &&
        searchParams.has("seat") &&
        Number.isInteger(groupId) &&
        groupId > 0 &&
        groupId <= 0xffffffff &&
        Number.isInteger(index) &&
        index >= 0 &&
        index < 16
    ) {
        return <VerifyGroupJoin groupId={groupId} index={index} />;
    }
    return <Invitation token={token} />;
}

// Both a full-page account prompt and an inline connection return here. A
// successful login alone is not proof that the intended seat was claimed.
function VerifyGroupJoin({
    groupId,
    index,
}: {
    groupId: number;
    index: number;
}) {
    const qc = useQueryClient();
    const result = useQuery({
        queryKey: ["tally", "verifyGroupJoin", groupId, index],
        gcTime: 0,
        retry: false,
        queryFn: async () => {
            const account = await qc.fetchQuery({
                ...queryCurrentUser,
                staleTime: 0,
            });
            if (!account) return false;
            const { expenseGroup: group } = await graphqlAuth<{
                expenseGroup: {
                    members: string[];
                    cancelled: boolean;
                    finalized: boolean;
                    seats: { index: number; claimed: boolean }[];
                } | null;
            }>(
                tallyAuthorized.authorized.graphql,
                `{ expenseGroup(id: ${groupId}) { members cancelled finalized seats { index claimed } } }`,
            );
            if (
                !group ||
                group.cancelled ||
                group.finalized ||
                group.members[index] !== account ||
                !group.seats.some((s) => s.index === index && s.claimed)
            )
                return false;
            await qc.invalidateQueries({
                queryKey: ["tally", "expenseGroups", account],
            });
            return true;
        },
    });
    if (result.isFetching || result.isPending)
        return <p role="status">Checking group membership…</p>;
    if (result.isError)
        return (
            <QueryError
                what="your group membership"
                onRetry={() => void result.refetch()}
            />
        );
    if (result.data) return <Navigate to={`/groups/${groupId}`} replace />;
    return (
        <Card className={cardClass}>
            <CardHeader>
                <CardTitle>Couldn’t confirm your seat</CardTitle>
                <CardDescription role="alert">
                    Check the connected account. The invitation may have been
                    claimed by someone else or the group may have closed. Ask
                    the owner to check your seat before requesting another link.
                </CardDescription>
            </CardHeader>
            <CardContent className="flex gap-2">
                <Button onClick={() => void result.refetch()}>
                    Check again
                </Button>
                <Button variant="outline" asChild>
                    <Link to="/groups">My groups</Link>
                </Button>
            </CardContent>
        </Card>
    );
}

function Invitation({ token }: { token: string | null }) {
    const { key: locationKey } = useLocation();
    const navigate = useNavigate();
    const queryClient = useQueryClient();
    const { data: user, isLoading: userLoading } = useCurrentUser();
    const { symbolOf } = useAssetMap();
    // Host LoginPrompt accepts the active Invite on connect. A normal
    // account switch does not run that redemption step.
    const { mutateAsync: connectAccount, isPending: connecting } = useMutation({
        mutationFn: (returnPath: string) =>
            supervisor.functionCall(
                {
                    service: "host",
                    plugin: "accounts",
                    intf: "activeApp",
                    method: "connectAccount",
                    params: [],
                },
                { enabled: true, returnPath },
            ),
    });
    const credit = useCreditLines();
    const { data: lines } = credit;

    const [reciprocal, setReciprocal] = useState<PendingReciprocal | null>(
        () => (token ? null : peekPendingReciprocal()),
    );

    const [groupAction, setGroupAction] = useState<"join" | "decline" | null>(
        null,
    );

    const imported = useQuery({
        enabled: !!token && !reciprocal,
        queryKey: ["tally", "importInvite", locationKey],
        queryFn: () => importInviteToken(z.string().parse(token)),
        retry: false,
        staleTime: Infinity,
        gcTime: 0,
    });

    const inviteId = imported.data;
    const invite = useQuery({
        enabled: inviteId !== undefined && !reciprocal,
        queryKey: ["tally", "invitation", inviteId],
        queryFn: () => fetchInvitation(inviteId!),
        refetchOnWindowFocus: false,
        refetchOnReconnect: false,
        gcTime: 0,
        retry: false,
    });

    useEffect(() => {
        if (reciprocal || token) return;
        const stored = peekPendingReciprocal();
        if (stored) setReciprocal(stored);
    }, [reciprocal, token]);

    useEffect(() => {
        if (reciprocal || connecting || groupAction || inviteId === undefined)
            return;
        const row = invite.data;
        // Rejection is persistent on this device. Don't reject a failed lookup.
        if (row === null || (row && (isExpired(row) || isClaimed(row)))) {
            void rejectActiveInvite().catch(() =>
                toast.error("Could not clear invitation"),
            );
        }
    }, [reciprocal, connecting, groupAction, inviteId, invite.data]);

    const alreadyLinedBack = useMemo(() => {
        if (!user || !reciprocal || !lines) return false;
        return lines.some(
            (l) =>
                l.creditor === user &&
                l.debtor === reciprocal.inviter &&
                l.assetId === reciprocal.assetId,
        );
    }, [user, reciprocal, lines]);

    const finishReciprocal = useCallback(() => {
        forgetPendingReciprocal();
        setReciprocal(null);
        navigate("/accounts", { replace: true });
    }, [navigate]);

    useEffect(() => {
        if (!reciprocal || userLoading) return;
        if (user && user === reciprocal.inviter) {
            finishReciprocal();
        }
    }, [reciprocal, user, userLoading, finishReciprocal]);

    const handleGroup = async (
        row: GroupInvite,
        action: "join" | "decline",
    ) => {
        setGroupAction(action);
        try {
            if (action === "decline") {
                await rejectActiveInvite();
                navigate("/groups", { replace: true });
                return;
            }

            const { data: current, error } = await invite.refetch();
            if (error) {
                toast.error(
                    "Couldn’t refresh the invitation. Please try again.",
                );
                return;
            }
            if (!current || isExpired(current) || isClaimed(current)) {
                toast.error("This invitation is no longer available.");
                return;
            }
            if (
                !("groupId" in current) ||
                current.groupId !== row.groupId ||
                current.index !== row.index ||
                current.name !== row.name ||
                current.inviter !== row.inviter
            ) {
                toast.error(
                    "The invitation changed. Review it before joining.",
                );
                return;
            }

            // The plugin keeps one active invitation per app, shared across tabs.
            const active = await imported.refetch();
            if (active.error || active.data !== inviteId) {
                toast.error(
                    "Couldn’t activate this invitation. Reopen the original link and try again.",
                );
                return;
            }
            const returnPath = `/invite?group=${row.groupId}&seat=${row.index}`;
            await connectAccount(returnPath);
            navigate(returnPath, { replace: true });
        } catch (e) {
            toast.error(
                e instanceof Error
                    ? e.message
                    : "Could not complete invitation",
            );
        } finally {
            setGroupAction(null);
        }
    };

    const claim = async (row: TallyInvite) => {
        const terms = termsFromInvite(row);
        rememberPendingReciprocal(terms);
        try {
            const active = await imported.refetch();
            if (active.error || active.data !== inviteId) {
                throw new Error("Reopen the original invitation and try again.");
            }
            await connectAccount("/invite");
        } catch (e) {
            forgetPendingReciprocal();
            toast.error(
                e instanceof Error ? e.message : "Could not claim invite",
            );
            return;
        }
        setReciprocal(terms);
        await queryClient.invalidateQueries({
            queryKey: QueryKey.currentUser(),
        });
        navigate("/invite", { replace: true });
    };

    if (reciprocal) {
        const bouncing = user && user === reciprocal.inviter;
        if (userLoading || bouncing || (user && credit.isPending)) {
            return (
                <Card className={cardClass}>
                    <CardHeader>
                        <div className="mx-auto">
                            <LoaderCircle className="h-12 w-12 animate-spin" />
                        </div>
                        <CardTitle className="text-center">Loading…</CardTitle>
                    </CardHeader>
                </Card>
            );
        }
        if (credit.isError) {
            return (
                <div className={cardClass}>
                    <QueryError
                        what="your credit limits"
                        onRetry={() => void credit.refetch()}
                    />
                    <Button
                        className="mt-3 w-full"
                        variant="outline"
                        onClick={finishReciprocal}
                    >
                        Continue without offering credit
                    </Button>
                </div>
            );
        }
        return (
            <ReciprocateLineForm
                terms={reciprocal}
                skipLine={alreadyLinedBack}
                onDone={finishReciprocal}
            />
        );
    }

    if (!token) {
        return (
            <Card className={cardClass}>
                <CardHeader>
                    <div className="mx-auto">
                        <TriangleAlert className="h-12 w-12" />
                    </div>
                    <CardTitle>Token not found</CardTitle>
                    <CardDescription>
                        This invitation link is missing its token. Ask the
                        sender for a new one.
                    </CardDescription>
                </CardHeader>
            </Card>
        );
    }

    if (imported.isLoading || invite.isLoading) {
        return (
            <Card className={cardClass}>
                <CardHeader>
                    <div className="mx-auto">
                        <LoaderCircle className="h-12 w-12 animate-spin" />
                    </div>
                    <CardTitle className="text-center">Loading…</CardTitle>
                </CardHeader>
            </Card>
        );
    }

    if (imported.error) {
        return (
            <Card className={cardClass}>
                <CardHeader>
                    <div className="mx-auto">
                        <TriangleAlert className="h-12 w-12" />
                    </div>
                    <CardTitle>Invalid invitation</CardTitle>
                    <CardDescription>
                        This link may have expired, been claimed, or been
                        revoked. Ask the sender for a new invitation.
                    </CardDescription>
                </CardHeader>
            </Card>
        );
    }

    const row = invite.data;
    if (invite.error) {
        return (
            <div className={cardClass}>
                <QueryError
                    what="this invitation"
                    onRetry={() => window.location.reload()}
                />
            </div>
        );
    }
    if (!row) {
        return (
            <Card className={cardClass}>
                <CardHeader>
                    <div className="mx-auto">
                        <TriangleAlert className="h-12 w-12" />
                    </div>
                    <CardTitle>Invite not found</CardTitle>
                    <CardDescription>
                        This Tally invite was already claimed, revoked, or never
                        existed. Ask the sender for a new one.
                    </CardDescription>
                </CardHeader>
            </Card>
        );
    }

    if (isClaimed(row)) {
        const claimedBy = "groupId" in row ? null : inviteClaimedBy(row);
        return (
            <Card className={cardClass}>
                <CardHeader>
                    <div className="mx-auto">
                        <TicketCheck className="h-12 w-12" />
                    </div>
                    <CardTitle>Invite already claimed</CardTitle>
                    <CardDescription>
                        This Tally invite was already claimed
                        {claimedBy ? ` by ${claimedBy}` : ""}. Ask the sender
                        for a new one if you still need it.
                    </CardDescription>
                </CardHeader>
            </Card>
        );
    }

    if (isExpired(row)) {
        return (
            <Card className={cardClass}>
                <CardHeader>
                    <div className="mx-auto">
                        <AlarmClockMinus className="h-12 w-12" />
                    </div>
                    <CardTitle>Expired invitation</CardTitle>
                    <CardDescription>
                        This invitation from {row.inviter} has expired. Ask them
                        for a new one.
                    </CardDescription>
                </CardHeader>
            </Card>
        );
    }

    if ("groupId" in row) {
        return (
            <Card className={cardClass}>
                <CardHeader>
                    <Users className="mx-auto h-12 w-12" />
                    <CardTitle>{row.name}</CardTitle>
                    <CardDescription>
                        {row.inviter} invited you to join this expense group.
                    </CardDescription>
                </CardHeader>
                <CardContent className="space-y-4 text-sm">
                    <p>
                        Any shares of past expenses assigned to you will count
                        toward your group balance.
                    </p>
                    <p>
                        Joining creates no credit line or deposit and does not
                        authorize any payment.
                    </p>
                    <p className="text-muted-foreground">
                        Connect an existing account or create a new one to join.
                    </p>
                    <div className="space-y-2">
                        <Button
                            className="w-full"
                            disabled={!!groupAction || connecting}
                            onClick={() => void handleGroup(row, "join")}
                        >
                            {groupAction === "join" ? "Joining…" : "Join group"}
                        </Button>
                        <Button
                            className="w-full"
                            variant="outline"
                            disabled={!!groupAction || connecting}
                            onClick={() => void handleGroup(row, "decline")}
                        >
                            {groupAction === "decline"
                                ? "Declining…"
                                : "Decline"}
                        </Button>
                    </div>
                </CardContent>
            </Card>
        );
    }

    const symbol = symbolOf(row.assetId);
    const limit = displayAmount(row.limit);
    const deposit = displayAmount(row.deposit);
    const hasLine = isPositiveAmount(row.limit);
    const hasDeposit = isPositiveAmount(row.deposit);

    return (
        <Card className={cardClass}>
            <CardHeader>
                <div className="mx-auto">
                    <TicketCheck className="h-12 w-12" />
                </div>
                <CardTitle>Join Tally</CardTitle>
                <CardDescription>
                    <span className="text-foreground font-medium">
                        {row.inviter}
                    </span>{" "}
                    invited you to Tally. These terms take effect when you claim
                    the invite.
                    {hasLine
                        ? " Accepting credit doesn’t create a debt."
                        : null}
                </CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
                <dl className="text-muted-foreground grid grid-cols-2 gap-x-3 gap-y-1 text-sm">
                    {hasLine ? (
                        <>
                            <dt>You can owe them up to</dt>
                            <dd className="text-foreground text-right font-mono">
                                {limit} {symbol}
                            </dd>
                            <dt>Repayments restore credit</dt>
                            <dd className="text-foreground text-right">
                                {row.depleteOnDebit ? "No" : "Yes"}
                            </dd>
                        </>
                    ) : null}
                    {hasDeposit ? (
                        <>
                            <dt>They’ll owe you for an expense</dt>
                            <dd className="text-foreground text-right font-mono">
                                {deposit} {symbol}
                            </dd>
                        </>
                    ) : null}
                </dl>
                <Button
                    className="w-full"
                    disabled={connecting}
                    onClick={() => void claim(row)}
                >
                    {connecting
                        ? "Connecting…"
                        : user
                          ? `Claim as ${user}`
                          : "Create or connect account"}
                </Button>
            </CardContent>
        </Card>
    );
}
