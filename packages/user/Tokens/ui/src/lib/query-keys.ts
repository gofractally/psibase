type QueryKeyGenerator<Prefix extends string = string> = (
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    ...args: any[]
) => readonly [prefix: Prefix, ...specifiers: unknown[]];

type OptionalUser = string | undefined | null;

// THE READS THAT ARE STILL CALLS: what a token's issuer asks to see on the
// Issue page (its holders, what it recorded for an account, the token's
// whole history), each read when the issuer presses for it. Everything
// else the wallet shows is a live query (lib/live.ts) and has no key.
const QueryKey = {
    /** What a token's issuer recorded for an account. */
    holder: (tokenId: number, account: string) =>
        ["holder", tokenId, account] as const,
    /** The holders of a token, for an issuer that sees all. */
    holders: (user: OptionalUser, tokenId: number) =>
        ["holders", user, tokenId] as const,
    /** The whole history of a token, for an issuer that sees all. */
    tokenHistory: (user: OptionalUser, tokenId: number) =>
        ["tokenHistory", user, tokenId] as const,
} as const satisfies Record<string, QueryKeyGenerator>;

export default QueryKey;
