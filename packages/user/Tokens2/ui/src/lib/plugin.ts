// The wallet's CLIENT PLUGIN as this page uses it: the reads of
// `client-plugin/api/src/lib.rs` whose answers the page draws as they come,
// and the events that say when to read again. Members are named as the
// plugin names them (its JSON). Written by hand from that file; only what
// the page reads is here.
// (`./wallet-plugin.ts` makes the connection; nothing here does anything.)
import type { ClientPlugin } from "@psibase/common-lib";

export type Page = {
    first: number | null;
    after: string | null;
    last: number | null;
    before: string | null;
};

export type Connection<T> = {
    edges: { node: T; cursor: string }[];
    pageInfo: { hasNextPage: boolean; endCursor: string };
    block: number;
};

export type PluginToken = {
    id: number;
    precision: number;
    symbol: string;
    unrecallable: boolean;
    issued: string;
    burned: string;
    max_issued: string;
    icon_hash: string;
};

export type Address = {
    trustee: string;
    beneficiary: string;
    kind: number;
    tag: string;
    name: string;
};

/** What a command would be given: here only what a row's button carries. */
export type Draft = {
    kind: string;
    token: number;
    account: string;
    amount: string;
    type_text: string;
    tag: string;
};

export type RowAction = {
    label: string;
    primary: boolean;
    /** Something is asked first (a form); false: the draft is complete. */
    form: boolean;
    draft: Draft;
};

/** A row as a view shows it: every word is here. */
export type Shown = {
    what: string;
    detail: string;
    /** The row's figure with its token ("1,204.5000 PSI"), and alone. */
    amount: string;
    figure: string;
    status: string;
    actions: RowAction[];
    /** The accounts written `@name` in `what`, `detail` and `status`. */
    names: string[];
};

/** One of the user's accounts of a token. */
export type AccountRow = {
    token: PluginToken;
    token_name: string;
    address: Address;
    /** Who keeps it; empty: the user. */
    keeper: string;
    /** "Yours", "Kept by @exchange". */
    group: string;
    route: string;
    amount: string;
    spendable: boolean;
    shown: Shown;
    /**
     * Of a balance: what of the token is the user's and is not in the
     * balance, each only where there is some, in this order: what waits
     * for them (the figure `shown.status` says as a sentence), what they
     * sent that waits, what others keep for them.
     */
    totals?: Total[] | null;
};

/** A total beside a balance: "5.0000", "waiting for you". */
export type Total = { figure: string; what: string };

export type Liveness = {
    state: string;
    label: string;
    title: string;
    text: string;
};

/** The head of the wallet's first screen. */
export type Home = {
    user: string;
    title: string;
    waiting: string;
    banner: string;
    banner_memo: string;
    banner_hint: string;
    banner_token: number;
    empty: string;
    liveness: Liveness;
    names: string[];
    /** Beside the banner: "1 more is waiting."; none: no others wait. */
    banner_more?: string | null;
};

export type PluginTransfer = {
    token_id: number;
    token: string;
    creditor: string;
    debitor: string;
    amount: string;
    memo: string;
    tag: string;
    incoming: boolean;
};

export type WaitingRow = { transfer: PluginTransfer; shown: Shown };

export type ActivityRow = {
    title: string;
    names: string[];
    memo: string;
    /** "5.0000 PSI"; and the figure with its sign, alone: "−5.0000". */
    amount: string;
    figure: string;
    sign: string;
    /** `in`, `out` or `none`. */
    effect: string;
    kind: string;
    token_id: number;
    token_name: string;
    time: string;
};

export type BalanceLine = {
    token: PluginToken;
    amount: string;
    held_for_me: string;
    held_for_others: string;
    state: string;
};

export type PluginHeld = {
    token_id: number;
    token: string;
    custodian: string;
    amount: string;
    kind: number;
    tag: string;
    withdrawable: boolean;
    whole_only: boolean;
};

export type PluginOwned = {
    token: PluginToken;
    ownership_pending: boolean;
    nft: number;
};

export type CustodyTerms = {
    takes_deposits: boolean;
    withdrawable: boolean;
    whole_only: boolean;
    opened: boolean;
    held: string;
    block: number;
};

export type Methods = {
    home: { args: Record<string, never>; result: Home };
    liveness: { args: Record<string, never>; result: Liveness };
    accounts: {
        args: { token: number; page: Page };
        result: Connection<AccountRow>;
    };
    waiting_rows: {
        args: { page: Page; from_now_on: boolean };
        result: Connection<WaitingRow>;
    };
    activity: {
        args: {
            token: number;
            address: Address | null;
            fuel_use: boolean;
            page: Page;
        };
        result: Connection<ActivityRow>;
    };
    balances: { args: { page: Page }; result: Connection<BalanceLine> };
    held_for_me: { args: { page: Page }; result: Connection<PluginHeld> };
    token: { args: { id: number }; result: PluginToken | null };
    find_token: { args: { name: string }; result: PluginToken | null };
    owned_tokens: { args: { page: Page }; result: Connection<PluginOwned> };
    custody: {
        args: { token: number; custodian: string; kind: number };
        result: CustodyTerms;
    };
};

type Nothing = Record<string, never>;

export type Events = {
    synced: { block: number };
    stale: { reason: string };
    answered: { block: number; reason: string };
    balance_changed: { balance: BalanceLine };
    escrow_changed: { token_id: number };
    token_changed: { token: PluginToken };
    owned_changed: Nothing;
    history_changed: { since: number; moves: number };
    liveness_changed: { liveness: Liveness };
};

export type WalletPlugin = ClientPlugin<Methods, Events>;

/** The first `n` of a list; then what follows `after`. */
export const first = (n: number, after: string | null = null): Page => ({
    first: n,
    after,
    last: null,
    before: null,
});

/** A cursor past what the plugin holds: what follows it is asked of the node. */
const atNode = (cursor: string) => cursor.startsWith("n:");

/**
 * Every row of a list THAT THE PLUGIN HOLDS: page after page of its own
 * tables, until one comes short or the list goes on at the node. (A
 * list's last page may say more follows with a cursor that begins "n:",
 * client-plugin/src/pages.rs: that is past what the plugin holds, each
 * page of it is a request to the node, and it is not read here.) At most
 * 1,000 rows: ten pages of a hundred.
 */
export async function all<T>(
    read: (page: Page) => Promise<Connection<T>>,
): Promise<T[]> {
    const SIZE = 100;
    const rows: T[] = [];
    let after: string | null = null;
    for (let pages = 0; pages < 10; pages++) {
        const got: Connection<T> = await read(first(SIZE, after));
        rows.push(...got.edges.map((edge) => edge.node));
        after = got.pageInfo.endCursor;
        if (got.edges.length < SIZE || !after || atNode(after)) break;
    }
    return rows;
}
