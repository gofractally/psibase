import {
    useInfiniteQuery,
    useMutation,
    useQuery,
    useQueryClient,
} from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { z } from "zod";

import { useInvalidateLedger } from "@/hooks/use-tally-mutations";
import { TALLY_SERVICE } from "@/lib/constants";
import { tallyAuthorized } from "@/lib/graphql";
import { forgetInviteToken, rememberInviteToken } from "@/lib/invite";
import { tallyErrorMessage } from "@/lib/tally-errors";

import { getCurrentUser } from "@shared/hooks/use-current-user";
import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";
import { invite } from "@shared/lib/plugins";
import { supervisor } from "@shared/lib/supervisor";
import { toast } from "@shared/shadcn/ui/sonner";

const raw = z.string().regex(/^\d+$/);
const summary = z.object({
    id: z.number().int().positive(),
    name: z.string(),
    owner: z.string(),
    members: z.array(z.string()),
    finalized: z.boolean(),
    cancelled: z.boolean(),
});
const transfer = z.object({
    debtor: z.string(),
    creditor: z.string(),
    assetId: z.number().int(),
    amount: raw,
});
const detail = summary.extend({
    revision: z.number().int(),
    seats: z.array(
        z.object({
            index: z.number().int().nonnegative(),
            label: z.string(),
            inviteId: z.number().int().nonnegative().nullable(),
            expiry: z.number().int().nonnegative(),
            claimed: z.boolean(),
        }),
    ),
    expenses: z.array(
        z.object({
            author: z.string(),
            payer: z.string(),
            memo: z.string(),
            assetId: z.number().int(),
            shares: z.array(raw),
        }),
    ),
    settlements: z.array(transfer),
    payments: z.array(
        transfer.extend({
            invoiceId: z.number().int().nullable(),
            remaining: raw.nullable(),
        }),
    ),
});
export type ExpenseGroup = z.infer<typeof detail>;
export function pendingMembers({ members, seats }: ExpenseGroup) {
    return new Set(
        seats.filter((s) => !s.claimed).map((s) => members[s.index]),
    );
}

export function useGroupInviteCost(enabled: boolean) {
    return useQuery({
        queryKey: ["invite", "cost", 1],
        enabled,
        queryFn: async () => {
            const data = await graphqlAuth<{ getInviteCost: unknown }>(
                invite.authorized.graphql,
                "{ getInviteCost(numAccounts: 1) }",
            );
            return z
                .string()
                .regex(/^\d+(\.\d+)?$/)
                .parse(data.getInviteCost);
        },
        refetchInterval: 30_000,
    });
}

const fields = "id name owner members finalized cancelled";
const keys = (user: string) => ["tally", "expenseGroups", user];

export function useExpenseGroups(user: string) {
    return useInfiniteQuery({
        queryKey: [...keys(user), "list"],
        initialPageParam: 0,
        queryFn: async ({ pageParam }) => {
            const args = pageParam ? `(before: ${pageParam})` : "";
            const data = await graphqlAuth<{ expenseGroups: unknown }>(
                tallyAuthorized.authorized.graphql,
                `{ expenseGroups${args} { ${fields} expenseCount } }`,
            );
            return z
                .array(summary.extend({ expenseCount: z.number().int() }))
                .parse(data.expenseGroups)
                .filter((g) => g.members.includes(user));
        },
        getNextPageParam: (page) =>
            page.length === 20 ? page[19].id : undefined,
        refetchInterval: 30_000,
        gcTime: 0,
    });
}

export function useExpenseGroup(user: string, id: number) {
    return useQuery({
        queryKey: [...keys(user), id],
        queryFn: async () => {
            const data = await graphqlAuth<{ expenseGroup: unknown }>(
                tallyAuthorized.authorized.graphql,
                `{ expenseGroup(id: ${id}) { ${fields} revision
                    seats { index label inviteId expiry claimed }
                    expenses { author payer memo assetId shares }
                    settlements { debtor creditor assetId amount }
                    payments { debtor creditor assetId amount invoiceId remaining }
                } }`,
            );
            const group = detail.nullable().parse(data.expenseGroup);
            return group?.id === id && group.members.includes(user)
                ? group
                : null;
        },
        refetchInterval: 15_000,
        gcTime: 0,
    });
}

const createdInvite = z.preprocess(
    (value) => {
        if (!value || typeof value !== "object") return value;
        const link = value as Record<string, unknown>;
        return {
            inviteId: link.inviteId ?? link.invite_id,
            inviteToken: link.inviteToken ?? link.invite_token,
        };
    },
    z.object({
        inviteId: z.number().int().nonnegative(),
        inviteToken: z.string().min(1),
    }),
);
export type CreatedInvite = z.infer<typeof createdInvite>;

type Action =
    | ["createInvitedGroup", string, string[], string[]]
    | ["addGroupMember" | "addGroupInvite", number, number, string]
    | ["renewGroupInvite" | "revokeGroupInvite", number, number, number]
    | ["createGroup", string, string[]]
    | ["addExpense", number, number, string, string, number, string[]]
    | ["removeExpense", number, number, number]
    | ["editExpense", number, number, number, string, string, number, string[]]
    | ["settleGroup", number, number, number]
    | ["cancelGroup", number, number];

export function useGroupAction(user: string) {
    const qc = useQueryClient();
    const invalidate = useInvalidateLedger();
    // Keep a page-local fallback for browsers that block local storage. Never return tokens to the mutation cache.
    const [created, setCreated] = useState<CreatedInvite[]>([]);
    const forget = useCallback((id: number) => {
        forgetInviteToken(id);
        setCreated((previous) =>
            previous.some((link) => link.inviteId === id)
                ? previous.filter((link) => link.inviteId !== id)
                : previous,
        );
    }, []);
    const mutation = useMutation({
        mutationFn: async (action: Action) => {
            const [method, ...params] = action;
            if (getCurrentUser(qc) !== user)
                throw new Error("Account changed. Review again.");
            const result = await supervisor.functionCall({
                service: TALLY_SERVICE,
                intf: "api",
                method,
                params,
            });
            if (
                action[0] === "createInvitedGroup" ||
                method === "addGroupInvite" ||
                method === "renewGroupInvite"
            ) {
                const links =
                    action[0] === "createInvitedGroup"
                        ? z
                              .array(createdInvite)
                              .length(action[3].length)
                              .safeParse(result)
                        : z.array(createdInvite).safeParse([result]);
                if (!links.success) {
                    toast.warning(
                        "Open the group and renew any missing links.",
                    );
                    return;
                }
                for (const link of links.data)
                    rememberInviteToken(link.inviteId, link.inviteToken);
                setCreated((previous) => [...previous, ...links.data]);
            }
        },
        onSuccess: (_, [method]) => {
            if (method === "createGroup") return;
            invalidate();
            void qc.invalidateQueries({ queryKey: ["tally", "invoice", user] });
        },
        onError: (e: Error) => toast.error(tallyErrorMessage(e.message)),
        // A failed edit can mean someone changed the revision while we were reviewing.
        onSettled: () => qc.invalidateQueries({ queryKey: keys(user) }),
    });
    return {
        created,
        forget,
        busy: mutation.isPending,
        run: (...action: Action) =>
            mutation.mutateAsync(action).then(
                () => true,
                () => false,
            ),
    };
}
