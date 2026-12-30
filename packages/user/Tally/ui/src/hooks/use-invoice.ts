import { useQuery } from "@tanstack/react-query";
import { z } from "zod";

import { isNamedAccount } from "@/lib/contacts";
import {
    type PayRequest,
    REQUEST_INVOICE,
    tallyAuthorized,
} from "@/lib/graphql";

import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";

const decimal = z.string().regex(/^\d+(\.\d+)?$/);
const requestSchema = z.object({
    id: z.number().int(),
    groupId: z.number().int().nullable(),
    kind: z.number().int(),
    poster: z.string(),
    counterparty: z.string(),
    assetId: z.number().int(),
    amount: decimal,
    remaining: decimal,
    memo: z.string(),
    expiresAt: z.number().int(),
    createdAt: z.number().int(),
    notify: z.boolean(),
    settleVia: z.string().nullable(),
    refId: z.string().nullable(),
});

async function fetchInvoice(
    user: string,
    id: number,
): Promise<PayRequest | null> {
    const data = await graphqlAuth<{ request: unknown }>(
        tallyAuthorized.authorized.graphql,
        `{ request(id: ${id}) {
            id groupId kind poster counterparty assetId amount remaining memo
            expiresAt createdAt notify settleVia refId
        } }`,
    );
    if (data.request === null) return null;
    const row = requestSchema.parse(data.request);
    if (
        row.id !== id ||
        row.kind !== REQUEST_INVOICE ||
        !isNamedAccount(row.poster) ||
        (isNamedAccount(row.counterparty) &&
            row.counterparty !== user &&
            row.poster !== user)
    )
        return null;
    return row;
}

export function useInvoice(user: string, id: number, enabled: boolean) {
    return useQuery({
        queryKey: ["tally", "invoice", user, id],
        queryFn: () => fetchInvoice(user, id),
        enabled,
        // Refetch when review ends, even if the app caches other queries longer.
        staleTime: 0,
        gcTime: 0,
        retry: 1,
        refetchInterval: 15_000,
    });
}
