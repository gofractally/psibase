import { type GraphQLUrlOptions, graphql } from "@shared/lib/graphql";

import { adminFetch } from "./admin-fetch";

export async function adminGraphql<T>(
    query: string,
    options: Omit<GraphQLUrlOptions, "headers" | "fetch"> = {},
): Promise<T> {
    return graphql<T>(query, { ...options, fetch: adminFetch });
}
