import type { UndefinedInitialDataOptions } from "@tanstack/react-query";
import type { QueryClient } from "@tanstack/react-query";

import { queryOptions, useQuery } from "@tanstack/react-query";
import { z } from "zod";

import { hostSession } from "../lib/host-session";
import { queryClient as defaultQueryClient } from "../lib/query-client";
import QueryKey from "../lib/query-keys";
import { Account, zAccount } from "../lib/schemas/account";
import { supervisor } from "../lib/supervisor";

export type GetCurrentUserRes = string | null;

/**
 * Which account this app is entered as, now: from the host in a page that
 * uses only the host, from the legacy supervisor in every other page and
 * wherever the host cannot say (../lib/host-session.ts).
 */
export const fetchCurrentUser = async (): Promise<GetCurrentUserRes> => {
    const session = await hostSession();
    if (session) return session.user ? zAccount.parse(session.user) : null;
    const res = await supervisor.functionCall({
        method: "getCurrentUser",
        params: [],
        service: "host",
        plugin: "accounts",
        intf: "api",
    });
    return res ? zAccount.parse(res) : null;
};

export const queryCurrentUser = queryOptions({
    queryKey: QueryKey.currentUser(),
    queryFn: fetchCurrentUser,
    staleTime: 60000,
});

export const useCurrentUser = (
    options?: Omit<
        UndefinedInitialDataOptions<
            string | null,
            Error,
            GetCurrentUserRes,
            ReturnType<typeof QueryKey.currentUser>
        >,
        "queryKey" | "queryFn"
    >,
) => {
    const queryOptions = options ?? {};
    return useQuery({ ...queryCurrentUser, ...queryOptions });
};

export const assertUser = (
    queryClient: QueryClient = defaultQueryClient,
): Account => zAccount.parse(queryClient.getQueryData(QueryKey.currentUser()));

export const getCurrentUser = (
    queryClient: QueryClient = defaultQueryClient,
): string | null => {
    const res = queryClient.getQueryData(QueryKey.currentUser());
    return res ? z.string().parse(res) : null;
};
