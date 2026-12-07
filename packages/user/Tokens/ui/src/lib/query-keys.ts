type QueryKeyGenerator<Prefix extends string = string> = (
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    ...args: any[]
) => readonly [prefix: Prefix, ...specifiers: unknown[]];

type OptionalUser = string | undefined | null;

const QueryKey = {
    /** Every history list of a user, whatever the token. */
    historyOf: (user: OptionalUser) => ["history", user] as const,
    history: (user: OptionalUser, tokenId: number) =>
        ["history", user, tokenId] as const,
    /** The tokens a user issues: those it created. */
    issuedTokens: (user: OptionalUser) => ["issuedTokens", user] as const,
    /** Where a user stands with a token: accepted, and the issuer's record. */
    acceptance: (user: OptionalUser, tokenId: number) =>
        ["acceptance", user, tokenId] as const,
    /** What a token's issuer recorded for an account. */
    holder: (tokenId: number, account: string) =>
        ["holder", tokenId, account] as const,
    /** The holders of a token, for an issuer that sees all. */
    holders: (user: OptionalUser, tokenId: number) =>
        ["holders", user, tokenId] as const,
    /** The whole history of a token, for an issuer that sees all. */
    tokenHistory: (user: OptionalUser, tokenId: number) =>
        ["tokenHistory", user, tokenId] as const,
    token: (tokenId: number | undefined) => ["token", tokenId] as const,
    /** What a symbol would cost to buy now. */
    symbolQuote: (name: string) => ["symbolQuote", name] as const,
    /** The symbols a user holds that are on no token. */
    freeSymbols: (user: OptionalUser) => ["freeSymbols", user] as const,
    /** A token as a person named it: a symbol or a number, lower case. */
    tokenNamed: (name: string) => ["tokenNamed", name] as const,
    /** The user's fuel as the billing service says it: credit and escrow. */
    fuel: (user: OptionalUser) => ["fuel", user] as const,
    /** What a custodian would take from the user and holds for them. */
    custody: (
        user: OptionalUser,
        tokenId: number | undefined,
        custodian: string,
        kind: number,
    ) => ["custody", user, tokenId, custodian, kind] as const,
    /** What is at one address of a token, and whether it is frozen. */
    addressState: (
        tokenId: number,
        address: {
            trustee: string;
            beneficiary: string;
            kind: number;
            tag: string;
        },
    ) =>
        [
            "addressState",
            tokenId,
            address.trustee,
            address.beneficiary,
            address.kind,
            address.tag,
        ] as const,
    /** The user's rows of one token, from both of its lists. */
    addresses: (user: OptionalUser, tokenId: number) =>
        ["addresses", user, tokenId] as const,
    /** Every address history of a user's of one token. */
    addressHistoryOf: (user: OptionalUser, tokenId: number) =>
        ["addressHistory", user, tokenId] as const,
    /** The history of one address of a token. */
    addressHistory: (
        user: OptionalUser,
        tokenId: number,
        address: {
            trustee: string;
            beneficiary: string;
            kind: number;
            tag: string;
        },
    ) =>
        [
            "addressHistory",
            user,
            tokenId,
            address.trustee,
            address.beneficiary,
            address.kind,
            address.tag,
        ] as const,
    /** One token's balances in three groups, as the client plugin answers them. */
    groups: (user: OptionalUser, tokenId: number) =>
        ["groups", user, tokenId] as const,
    /** The user's tokens with their three figures, as the client plugin answers them. */
    figures: (user: OptionalUser) => ["figures", user] as const,
    /** What the user lets apps take without being asked each time. */
    standing: (user: OptionalUser) => ["standing", user] as const,
} as const satisfies Record<string, QueryKeyGenerator>;

export default QueryKey;
