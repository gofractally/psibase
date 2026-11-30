import type { Account } from "@shared/lib/schemas/account";

type QueryKeyGenerator<Prefix extends string = string> = (
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    ...args: any[]
) => readonly [prefix: Prefix, ...specifiers: unknown[]];

export type OptionalAccount = Account | undefined | null;

const QueryKey = {
    home: (account: OptionalAccount) => ["home", account] as const,
    usage: (account: OptionalAccount) => ["usage", account] as const,
    jobs: (account: OptionalAccount) => ["jobs", account] as const,
    provider: () => ["provider"] as const,
    listing: (cid: string) => ["listing", cid] as const,
    console: (job: number) => ["console", job] as const,
} as const satisfies Record<string, QueryKeyGenerator>;

export default QueryKey;
