import { PluginInterface } from "@shared/hooks/plugin-function";
import { Account } from "@shared/lib/schemas/account";

import { Authorized } from "./authorized-graphql-plugin";

// The interface of packages/user/Tokens/plugin/wit/world.wit.
// Account names are strings; amounts are decimal strings with exactly the
// token's number of decimal places. A tag is a 64-bit number (`u64` in the
// wit): a `bigint` here, 0n for none, never text. An icon is the bytes of
// its handle in the content store (`list<u8>`): a `Uint8Array`, empty for
// none; a page asks its own host for the image, at
// `/proxy/ipfs/ipfs/<cidText(icon)>` (`cidText` of @psibase/common-lib).

type TID = number;
type Decimal = string;
/** A tag: a 64-bit number, 0n for none. */
type Tag = bigint;

export type TokenInfo = {
    id: TID;
    precision: number;
    /** The issuer's name of the token ("usd-savings"); empty while it has none. */
    name: string;
    /**
     * What the token is called, whole: the name alone where it is its
     * issuer's own name ("psi"), else "mybank.usd-savings"; "alice.#7"
     * while its issuer has not named it. A page shows this, exactly as
     * given.
     */
    label: string;
    /** The token's issuer: the account that created it, for good. */
    issuer: string;
    /** The issuer gave up taking it from holders. */
    unrecallable: boolean;
    /** The issuer gave up freezing addresses. */
    unfreezable: boolean;
    /** The issuer gave up cancelling the issuance. */
    uncancellable: boolean;
    /** The issuer chooses who may accept the token (bit 2 of `proxies`). */
    approvesHolders: boolean;
    /** The issuer has no say over who holds it, for good. */
    openToAll: boolean;
    /**
     * Issuer overrides, as bits (1 transfers, 2 who may hold it, 4
     * set-up, 8 balances): the groups of the token's actions routed to
     * its issuer's contract now, and those it may still come to route.
     * `mayProxy` not 0: this token is run by its issuer's contract; the
     * network guarantees only its interface.
     */
    proxies: number;
    mayProxy: number;
    /**
     * 0, or the issuance is cancelled and this is the time (seconds
     * since 1970) from which anyone may remove what is left of it.
     */
    cancelled: number;
    /** The issuer may read every balance and transfer of the token. */
    issuerSeesAll: boolean;
    issued: Decimal;
    /** What was destroyed: the amount at the token's retired address. */
    retired: Decimal;
    maxIssued: Decimal;
    /** The icon's handle in the content store, 36 bytes; empty for none. */
    icon: Uint8Array;
};

/** The first hundred tokens a user issues (those it created). */
export type IssuedTokenList = {
    tokens: TokenInfo[];
    /** The user issues more than these. */
    more: boolean;
};

/** What a token's issuer recorded for an account before it accepts the token. */
export type HolderStanding = "none" | "approved" | "rejected";

/** What an app is told of the user and a token: `helpers.acceptance`. */
export type TokenAcceptance = "none" | "accepted" | "rejected";

/** Where the signed-in user stands with one token. */
export type AcceptanceState = {
    token: TokenInfo;
    /** The user has accepted the token: it has a balance of it. */
    accepted: boolean;
    standing: HolderStanding;
    /** Not accepted, and rejected by the issuer: accepting would fail. */
    refused: boolean;
};

/** One holder of a token, as its issuer reads it. */
export type HolderRow = {
    account: string;
    amount: Decimal;
    frozen: boolean;
};

export type HolderPage = {
    holders: HolderRow[];
    /** Pass as `after` for the next page; empty at the end. */
    next: string;
};

/**
 * What the user does with deposits of a token to their balance: they wait
 * to be accepted (the default), they land, or they fail.
 */
export type TokenState = "ask" | "accept" | "reject";

export type Balance = {
    tokenId: TID;
    /** What the user can spend. */
    amount: Decimal;
    /** The total others hold that the user could withdraw. */
    heldForMe: Decimal;
    /** The total the user holds for others. */
    heldForOthers: Decimal;
    state: TokenState;
    /** The token's issuer has frozen the user's balance. */
    frozen: boolean;
    /** The user has accepted the token: it has a balance of it. */
    accepted: boolean;
};

/**
 * Where funds are: `trustee` holds them for `beneficiary`. The same
 * account as both, kind 0 and no tag is that account's own balance.
 */
export type Address = {
    trustee: string;
    beneficiary: string;
    /** 0 none, 1 a transfer that waits; from 16 up, the trustee's. */
    kind: number;
    /** 0n for none. An address of kind 0 has none. */
    tag: Tag;
};

/** An address's terms, each as a plain yes or no. */
export type EscrowTerms = {
    trusteeWithdraws: boolean;
    beneficiaryWithdraws: boolean;
    /** Somebody other than its two accounts may deposit. */
    strangersDeposit: boolean;
    /** The row stays when it is empty. */
    keptAtZero: boolean;
    /** Funds leave it only as the whole amount. */
    allOrNothing: boolean;
};

/**
 * One row of a token as its trustee and its beneficiary read it: an own
 * balance, an escrow, or a transfer that waits (kind 1).
 */
export type AddressRow = {
    tokenId: TID;
    trustee: string;
    beneficiary: string;
    kind: number;
    tag: Tag;
    amount: Decimal;
    terms: EscrowTerms;
    /** The token's issuer has frozen it. */
    frozen: boolean;
    /** The standing orders for proofs of what leaves it. */
    trusteeProves: boolean;
    beneficiaryProves: boolean;
    /** For a transfer that waits: what its sender said. */
    memo: string;
};

/** A page of the user's rows of one token, from both of its lists. */
export type AddressPage = {
    rows: AddressRow[];
    /** Where each list goes on; nothing: it was read to its end. */
    nextMine?: string | null;
    nextHeld?: string | null;
    /** The block the page was read at. */
    block: number;
};

/** What is at an address of a token. */
export type AddressState = {
    amount: Decimal;
    /** There is a row there. */
    exists: boolean;
    frozen: boolean;
};

/** A transfer that waits: `creditor` sent it, `debitor` has not accepted it. */
export type PendingTransfer = {
    tokenId: TID;
    creditor: string;
    debitor: string;
    amount: Decimal;
    /** What the sender said it is for; read from the history. */
    memo: string;
    /** Which transfer this is, for `accept`, `decline` and `cancel`; never 0n. */
    tag: Tag;
    /** The token's issuer has frozen it. */
    frozen: boolean;
};

/**
 * Tokens `custodian` (normally a service, such as an exchange or the
 * resource service) holds for `account`.
 */
/** One token the user holds some of, as another app shows it. */
export type UserBalance = {
    tokenId: TID;
    /** What the user can spend, as a decimal with the token's places. */
    balance: Decimal;
    /** What the token is called, shown exactly as given. */
    label: string;
    precision: number;
    /** The icon's handle in the content store, 36 bytes; empty for none. */
    icon: Uint8Array;
};

/** A payment an app took under a standing permission. */
export type StandingPayment = {
    /** Seconds since 1970. */
    at: number | bigint;
    amount: Decimal;
    memo: string;
};

/**
 * What the user lets an app take from their balance without being asked
 * each time. Amounts are decimals with the token's places.
 */
export type StandingPermission = {
    app: string;
    tokenId: TID;
    /** What the token is called, shown exactly as given. */
    label: string;
    precision: number;
    /** The most one payment may be. */
    each: Decimal;
    /** The most the app may take in any `days` days. */
    total: Decimal;
    days: number;
    /** What it took that counts now, and what it may still take. */
    taken: Decimal;
    left: Decimal;
    /** When the user allowed it, seconds since 1970. */
    since: number | bigint;
    /** The latest payments, newest first. */
    payments: StandingPayment[];
};

export type Held = {
    custodian: string;
    account: string;
    tokenId: TID;
    amount: Decimal;
    /** The kind of the escrow: whatever its custodian means by it. */
    kind: number;
    /** Which of several escrows this is; 0n for the one without a tag. */
    tag: Tag;
    /** The account may take these back itself (`withdraw`). */
    withdrawable: boolean;
    /** They leave only all at once. */
    wholeOnly: boolean;
    /** The token's issuer has frozen it. */
    frozen: boolean;
};

/**
 * What a custodian would take from the user and holds for them, in its
 * holding of one type without a tag. The terms are that escrow's own where
 * there is one, and otherwise those the custodian offers now.
 */
export type Custody = {
    /** A deposit by the user would be taken there. */
    takesDeposits: boolean;
    /** The user may take back what is held there themselves. */
    withdrawable: boolean;
    /** What is held there leaves only all at once. */
    wholeOnly: boolean;
    /** There is an escrow there already (it may hold nothing). */
    opened: boolean;
    /** The token's issuer has frozen it: nothing goes in or out. */
    frozen: boolean;
    /** What is held for the user there now. */
    held: Decimal;
};

export type Wallet = {
    user: string;
    block: number;
    /** The block the view began at, and the movements naming the user it has taken since. */
    since: number;
    moves: number;
    tokens: TokenInfo[];
    balances: Balance[];
    /** Transfers that wait, either way. */
    pending: PendingTransfer[];
    /** What others hold for the user, other than waiting transfers. */
    heldForMe: Held[];
    /** The user has more of these than the view holds. */
    moreBalances: boolean;
    morePending: boolean;
    moreHeld: boolean;
};

export type LiveView = {
    /** Opaque; handed back to `apply` unchanged. */
    state: Uint8Array;
    wallet: Wallet;
    restart: boolean;
};

export type ActivityKind =
    | "minted"
    | "burned"
    | "taken"
    | "transferred"
    | "credited"
    | "debited"
    | "returned"
    | "held"
    | "released"
    | "moved";

export type Activity = {
    cursor: string;
    kind: string;
    tokenId: TID;
    /**
     * Where the funds were: `fromHolder` held them for `fromOwner` (the
     * same account twice is that account's own balance), under `fromKind`.
     * For minted both are the issuer (its unissued address, kind 2).
     */
    fromHolder: string;
    fromOwner: string;
    fromKind: number;
    /** Where they went, likewise. For burned both are the issuer (kind 3). */
    toHolder: string;
    toOwner: string;
    toKind: number;
    /** What it did to the user's own balance. */
    effect: "neither" | "incoming" | "outgoing";
    amount: Decimal;
    /** What whoever made this movement said. */
    memo: string;
    /** The tag of the waiting transfer it sent or ended; else 0n. */
    waitingTag: Tag;
    /** For one that ended a waiting transfer: what its sender said. */
    sentMemo: string;
    /** Whose act it was: a party of the address it left, or the issuer. */
    by: string;
    /** ISO-8601; empty if not known. */
    time: string;
};

export type ActivityPage = {
    items: Activity[];
    /** Pass as `after` for the next page; empty at the end. */
    next: string;
    /** The block the page was read at. */
    block: number;
};

/**
 * A token's settings. `issuer-sees-all` is given when a token is created
 * (`createWith`) and is refused by `setFlag`.
 */
export type TokenFlag =
    | "unrecallable"
    | "unfreezable"
    | "uncancellable"
    | "approves-holders"
    | "open-to-all"
    | "issuer-sees-all";

class Live extends PluginInterface {
    protected override readonly _intf = "live" as const;

    /** The GraphQL text of the wallet query, for `queryOwnService`. */
    get query() {
        return this._call<[watch: TID[]], string>("query");
    }

    /** The view the query's answer, read at `block`, describes. */
    get open() {
        return this._call<
            [answer: string, block: number, watch: TID[]],
            LiveView
        >("open");
    }

    get apply() {
        return this._call<
            [state: Uint8Array, block: number, events: Uint8Array[]],
            LiveView
        >("apply");
    }
}

class Transfer extends PluginInterface {
    protected override readonly _intf = "transfer" as const;

    /**
     * With `requireAck` the transfer waits to be accepted even by a
     * receiver who accepts the token.
     */
    get send() {
        return this._call<
            [
                tokenId: TID,
                to: Account,
                amount: Decimal,
                memo: string,
                requireAck: boolean,
            ]
        >("send");
    }

    /**
     * Accepts the waiting transfer `tag`: all of it, which is `amount`.
     * `memo` is what the user says on accepting (empty for nothing).
     */
    get accept() {
        return this._call<
            [
                tokenId: TID,
                creditor: Account,
                tag: Tag,
                amount: Decimal,
                memo: string,
            ]
        >("accept");
    }

    /**
     * The first payment of a token: the user accepts the token (agrees to
     * its issuer's terms) and the waiting transfer `tag`, in one
     * transaction.
     */
    get acceptFirst() {
        return this._call<
            [
                tokenId: TID,
                creditor: Account,
                tag: Tag,
                amount: Decimal,
                memo: string,
            ]
        >("acceptFirst");
    }

    get decline() {
        return this._call<
            [
                tokenId: TID,
                creditor: Account,
                tag: Tag,
                amount: Decimal,
                memo: string,
            ]
        >("decline");
    }

    get cancel() {
        return this._call<
            [
                tokenId: TID,
                debitor: Account,
                tag: Tag,
                amount: Decimal,
                memo: string,
            ]
        >("cancel");
    }

    /** Takes what `custodian` holds for the user into the user's balance. */
    /**
     * Puts some of the user's balance into what `custodian` holds for
     * them, in its holding of type `kind`.
     */
    get deposit() {
        return this._call<
            [
                tokenId: TID,
                custodian: Account,
                kind: number,
                amount: Decimal,
                memo: string,
            ]
        >("deposit");
    }

    /**
     * The same into what `custodian` holds for somebody else: it is the
     * beneficiary's from then on.
     */
    get depositFor() {
        return this._call<
            [
                tokenId: TID,
                custodian: Account,
                beneficiary: Account,
                kind: number,
                amount: Decimal,
                memo: string,
            ]
        >("depositFor");
    }

    get withdraw() {
        return this._call<
            [
                tokenId: TID,
                custodian: Account,
                kind: number,
                tag: Tag,
                amount: Decimal,
            ]
        >("withdraw");
    }

    get burn() {
        return this._call<[tokenId: TID, amount: Decimal, memo: string]>(
            "burn",
        );
    }

    /**
     * Places (`on`) or withdraws the user's own standing order on an
     * address the user is a party of.
     */
    get setOrder() {
        return this._call<[tokenId: TID, at: Address, on: boolean]>(
            "setOrder",
        );
    }

    /**
     * The user, as its trustee, opens an escrow before it is funded, on
     * these terms and with the user's standing order (`order`).
     */
    get setUpEscrow() {
        return this._call<
            [
                tokenId: TID,
                beneficiary: Account,
                kind: number,
                tag: Tag,
                terms: EscrowTerms,
                order: boolean,
            ]
        >("setUpEscrow");
    }

    /**
     * Moves some of the user's balance into an escrow of the user's own,
     * `{user, beneficiary, kind, tag}` (`terms` given: it is opened on
     * them first).
     */
    get setAside() {
        return this._call<
            [
                tokenId: TID,
                beneficiary: Account,
                kind: number,
                tag: Tag,
                amount: Decimal,
                memo: string,
                terms: EscrowTerms | undefined,
            ]
        >("setAside");
    }

    /** Takes it back from such an escrow into the user's balance. */
    get takeBack() {
        return this._call<
            [
                tokenId: TID,
                beneficiary: Account,
                kind: number,
                tag: Tag,
                amount: Decimal,
                memo: string,
            ]
        >("takeBack");
    }
}

class Settings extends PluginInterface {
    protected override readonly _intf = "settings" as const;

    /** Accepting a token: agreeing to its issuer's terms. Once. */
    get acceptToken() {
        return this._call<[tokenId: TID]>("acceptToken");
    }

    get setTokenState() {
        return this._call<[tokenId: TID, state: TokenState]>("setTokenState");
    }
}

class Issuer extends PluginInterface {
    protected override readonly _intf = "issuer" as const;

    get create() {
        return this._call<[precision: number, maxIssued: Decimal]>("create");
    }

    /**
     * `create`, with the settings the token starts with and the groups
     * of its actions its issuer may come to route to its own contract
     * (bits: 1 transfers, 2 who may hold it, 4 set-up, 8 balances).
     */
    get createWith() {
        return this._call<
            [
                precision: number,
                maxIssued: Decimal,
                settings: TokenFlag[],
                mayProxy: number,
            ]
        >("createWith");
    }

    /** Which groups ask the issuer's contract first, from now on. */
    get setProxies() {
        return this._call<[tokenId: TID, proxies: number]>("setProxies");
    }

    /** Gives up, for good, the right to route these groups. */
    get giveUpProxy() {
        return this._call<[tokenId: TID, groups: number]>("giveUpProxy");
    }

    /** Cancels the issuance, for good: holders lose what they held. */
    get cancel() {
        return this._call<[tokenId: TID, days: number]>("cancel");
    }

    /** Removes what is stored of a cancelled token: at most 32 things. */
    get sweep() {
        return this._call<
            [
                tokenId: TID,
                rows: Address[],
                offers: [trustee: Account, kind: number][],
                holders: Account[],
                withRecord: boolean,
            ]
        >("sweep");
    }

    /** The issuer approves an account before it accepts the token. */
    get allowHolder() {
        return this._call<[tokenId: TID, account: Account]>("allowHolder");
    }

    /** The issuer rejects an account: its accepting the token will fail. */
    get denyHolder() {
        return this._call<[tokenId: TID, account: Account]>("denyHolder");
    }

    /** Takes away what the issuer recorded for an account. */
    get forgetHolder() {
        return this._call<[tokenId: TID, account: Account]>("forgetHolder");
    }

    get mint() {
        return this._call<[tokenId: TID, amount: Decimal, memo: string]>(
            "mint",
        );
    }

    /**
     * The issuer's transfer out of any address of its token (what was
     * "recall"): to the retired address (`destroy`), or to its own balance.
     */
    get take() {
        return this._call<
            [
                tokenId: TID,
                from: Address,
                amount: Decimal,
                memo: string,
                destroy: boolean,
            ]
        >("take");
    }

    /** The issuer freezes or unfreezes an address of its token. */
    get freeze() {
        return this._call<[tokenId: TID, at: Address, frozen: boolean]>(
            "freeze",
        );
    }

    get setFlag() {
        return this._call<[tokenId: TID, flag: TokenFlag, enabled: boolean]>(
            "setFlag",
        );
    }

    /**
     * Takes the token's icon away. (Setting one is the wallet's client
     * plugin's `set_icon`, which stores the image in the Files app.)
     */
    get removeIcon() {
        return this._call<[tokenId: TID]>("removeIcon");
    }
}

class Queries extends PluginInterface {
    protected override readonly _intf = "queries" as const;

    get token() {
        return this._call<[tokenId: TID], TokenInfo | undefined | null>(
            "token",
        );
    }

    /** A token by what a person typed: "3", "#3" or its label ("psi", "mybank.usd-savings", "alice.#3"). */
    get findToken() {
        return this._call<[name: string], TokenInfo | undefined | null>(
            "findToken",
        );
    }

    /** The tokens the signed-in user issues: those it created. */
    get issuedTokens() {
        return this._call<[], IssuedTokenList>("issuedTokens");
    }

    /** Where the signed-in user stands with a token. */
    get acceptance() {
        return this._call<[tokenId: TID], AcceptanceState>("acceptance");
    }

    /** What a token's issuer recorded for `account`: for it and the issuer. */
    get holder() {
        return this._call<[tokenId: TID, account: Account], HolderStanding>(
            "holder",
        );
    }

    /** The holders of a token created to let its issuer see all. */
    get holders() {
        return this._call<
            [tokenId: TID, first: number, after: string],
            HolderPage
        >("holders");
    }

    /** The whole history of such a token, newest first. */
    get tokenHistory() {
        return this._call<
            [tokenId: TID, first: number, after: string],
            ActivityPage
        >("tokenHistory");
    }

    /** `tokenId` 0 is every token; `after` empty is the newest. */
    get history() {
        return this._call<
            [tokenId: TID, first: number, after: string],
            ActivityPage
        >("history");
    }

    /**
     * Whether `custodian` would take the user's deposit in its holding of
     * type `kind` (16 and up), on what terms, and what it holds there now.
     */
    get custody() {
        return this._call<
            [tokenId: TID, custodian: Account, kind: number],
            Custody
        >("custody");
    }

    /**
     * What is at one address of a token, and whether it is frozen: for its
     * two accounts and the token's issuer.
     */
    get addressAt() {
        return this._call<[tokenId: TID, at: Address], AddressState>(
            "addressAt",
        );
    }

    /**
     * A page of the user's rows of one token, from both lists: `first` of
     * each, each after its own cursor (empty: from the start; undefined:
     * that list is not asked for).
     */
    get addresses() {
        return this._call<
            [
                tokenId: TID,
                first: number,
                afterMine: string | undefined,
                afterHeld: string | undefined,
            ],
            AddressPage
        >("addresses");
    }

    /** The history of one address of a token the user is a party of. */
    get addressHistory() {
        return this._call<
            [tokenId: TID, at: Address, first: number, after: string],
            ActivityPage
        >("addressHistory");
    }
}

/** For other apps: the user's balances, and amounts as decimals. */
class Helpers extends PluginInterface {
    protected override readonly _intf = "helpers" as const;

    /**
     * Whether the signed-in user has accepted a token: one fact about the
     * one token named, for an app that will not act for a user who has
     * not. On "none", show the token's terms address.
     */
    get acceptance() {
        return this._call<[tokenId: TID], TokenAcceptance>("acceptance");
    }

    /** What the signed-in user can spend, a line per token they hold. */
    get getUserBalances() {
        return this._call<[], UserBalance[]>("getUserBalances");
    }

    /** The same for one token; nothing if the user holds none of it. */
    get getUserBalance() {
        return this._call<[tokenId: TID], UserBalance | undefined | null>(
            "getUserBalance",
        );
    }

    /** "100.00" of a token with 4 decimal places is 1000000. */
    get decimalToU64() {
        return this._call<[tokenId: TID, amount: Decimal], number | bigint>(
            "decimalToU64",
        );
    }

    /** 1000000 of a token with 4 decimal places is "100.0000". */
    get u64ToDecimal() {
        return this._call<[tokenId: TID, amount: number | bigint], Decimal>(
            "u64ToDecimal",
        );
    }
}

/**
 * Standing permissions: an app the user allowed takes payments from their
 * balance, within limits, without the user being asked each time. An app
 * asks for one by sending the visitor to the wallet's `/permission-request`
 * page (the plugin's `standing` interface says how).
 */
class Standing extends PluginInterface {
    protected override readonly _intf = "standing" as const;

    /**
     * The calling app takes a payment to its own account. `expectedUser`
     * is the account the app's page showed when the payment was asked for.
     */
    get pay() {
        return this._call<
            [tokenId: TID, amount: Decimal, memo: string, expectedUser: string]
        >("pay");
    }

    /** What the calling app is allowed in this token, if anything. */
    get mine() {
        return this._call<[tokenId: TID], StandingPermission | null>("mine");
    }

    /** The calling app gives up what it was allowed in this token. */
    get giveUp() {
        return this._call<[tokenId: TID]>("giveUp");
    }

    /** The wallet's own: saves what the user allowed on its page. */
    get allow() {
        return this._call<
            [
                app: string,
                tokenId: TID,
                each: Decimal,
                total: Decimal,
                days: number,
            ]
        >("allow");
    }

    /** The wallet's own: takes a permission back. */
    get revoke() {
        return this._call<[app: string, tokenId: TID]>("revoke");
    }

    /** The wallet's own: every permission the user gave on this browser. */
    get all() {
        return this._call<[], StandingPermission[]>("all");
    }
}

export class Plugin {
    readonly live: Live;
    readonly transfer: Transfer;
    readonly settings: Settings;
    readonly issuer: Issuer;
    readonly queries: Queries;
    readonly helpers: Helpers;
    readonly standing: Standing;
    readonly authorized: Authorized;

    constructor(readonly service: Account) {
        this.live = new Live();
        this.transfer = new Transfer();
        this.settings = new Settings();
        this.issuer = new Issuer();
        this.queries = new Queries();
        this.helpers = new Helpers();
        this.standing = new Standing();
        this.authorized = new Authorized();

        const instances = [
            this.live,
            this.transfer,
            this.settings,
            this.issuer,
            this.queries,
            this.helpers,
            this.standing,
            this.authorized,
        ] as PluginInterface[];

        for (const instance of instances) {
            Object.assign(instance, { _service: service });
        }
    }
}
