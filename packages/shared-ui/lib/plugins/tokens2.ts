import { PluginInterface } from "@shared/hooks/plugin-function";
import { Account } from "@shared/lib/schemas/account";

import { Authorized } from "./authorized-graphql-plugin";

// The interface of packages/user/Tokens2/plugin/wit/world.wit.
// Account names are strings; amounts are decimal strings with exactly the
// token's number of decimal places.

type TID = number;
type Decimal = string;

export type TokenInfo = {
    id: TID;
    precision: number;
    /** The token's symbol ("cfe"); empty if it has none. */
    symbol: string;
    unrecallable: boolean;
    issued: Decimal;
    burned: Decimal;
    maxIssued: Decimal;
    /** Hex sha-256 of the icon; empty for none. */
    iconHash: string;
};

/** A token on the issuer's page. */
export type OwnedToken = {
    token: TokenInfo;
    /** Ownership waits for the user to accept it (`acceptOwnership`). */
    ownershipPending: boolean;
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
};

/** A transfer that waits: `creditor` sent it, `debitor` has not accepted it. */
export type PendingTransfer = {
    tokenId: TID;
    creditor: string;
    debitor: string;
    amount: Decimal;
    /** What the sender said it is for. */
    memo: string;
    /** Which transfer this is, for `accept`, `decline` and `cancel`. */
    tag: string;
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
    /** The token's symbol ("cfe"); empty if it has none. */
    symbol: string;
    precision: number;
    /** Hex sha-256 of the icon; empty for none. */
    iconHash: string;
};

export type Held = {
    custodian: string;
    account: string;
    tokenId: TID;
    amount: Decimal;
    /** The type of the escrow: 2 is fuel. */
    kind: number;
    /** Which of several escrows this is; empty for the one without a tag. */
    tag: string;
    /** The account may take these back itself (`withdraw`). */
    withdrawable: boolean;
    /** They leave only all at once. */
    wholeOnly: boolean;
};

export type Wallet = {
    user: string;
    block: number;
    tokens: TokenInfo[];
    balances: Balance[];
    /** Transfers that wait, either way. */
    pending: PendingTransfer[];
    /** What others hold for the user, other than waiting transfers. */
    heldForMe: Held[];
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
    | "recalled"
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
     * same account twice is that account's own balance). Empty for minted.
     */
    fromHolder: string;
    fromOwner: string;
    /** Where they went, likewise. Empty for burned and recalled. */
    toHolder: string;
    toOwner: string;
    /** What it did to the user's own balance. */
    effect: "neither" | "incoming" | "outgoing";
    amount: Decimal;
    memo: string;
    /** ISO-8601; empty if not known. */
    time: string;
};

export type ActivityPage = {
    items: Activity[];
    /** Pass as `after` for the next page; empty at the end. */
    next: string;
};

export type TokenFlag = "unrecallable";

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

    /** Accepts the waiting transfer `tag`: all of it, which is `amount`. */
    get accept() {
        return this._call<
            [tokenId: TID, creditor: Account, tag: string, amount: Decimal]
        >("accept");
    }

    get decline() {
        return this._call<
            [tokenId: TID, creditor: Account, tag: string, amount: Decimal]
        >("decline");
    }

    get cancel() {
        return this._call<
            [tokenId: TID, debitor: Account, tag: string, amount: Decimal]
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

    get withdraw() {
        return this._call<
            [
                tokenId: TID,
                custodian: Account,
                kind: number,
                tag: string,
                amount: Decimal,
            ]
        >("withdraw");
    }

    get burn() {
        return this._call<[tokenId: TID, amount: Decimal, memo: string]>(
            "burn",
        );
    }
}

class Settings extends PluginInterface {
    protected override readonly _intf = "settings" as const;

    get setTokenState() {
        return this._call<[tokenId: TID, state: TokenState]>("setTokenState");
    }
}

class Issuer extends PluginInterface {
    protected override readonly _intf = "issuer" as const;

    get create() {
        return this._call<[precision: number, maxIssued: Decimal]>("create");
    }

    get acceptOwnership() {
        return this._call<[tokenId: TID]>("acceptOwnership");
    }

    get mint() {
        return this._call<[tokenId: TID, amount: Decimal, memo: string]>(
            "mint",
        );
    }

    get recall() {
        return this._call<
            [tokenId: TID, from: Account, amount: Decimal, memo: string]
        >("recall");
    }

    get setFlag() {
        return this._call<[tokenId: TID, flag: TokenFlag, enabled: boolean]>(
            "setFlag",
        );
    }

    /** `mime` is image/png, image/jpeg or image/webp; at most 32 KiB. */
    get setIcon() {
        return this._call<[tokenId: TID, image: Uint8Array, mime: string]>(
            "setIcon",
        );
    }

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

    /** A token by what a person typed: "3", "#3" or its symbol. */
    get findToken() {
        return this._call<[name: string], TokenInfo | undefined | null>(
            "findToken",
        );
    }

    get ownedTokens() {
        return this._call<[], OwnedToken[]>("ownedTokens");
    }

    /** `tokenId` 0 is every token; `after` empty is the newest. */
    get history() {
        return this._call<
            [tokenId: TID, first: number, after: string],
            ActivityPage
        >("history");
    }
}

/** For other apps: the user's balances, and amounts as decimals. */
class Helpers extends PluginInterface {
    protected override readonly _intf = "helpers" as const;

    /** What the signed-in user can spend, a line per token they hold. */
    get getUserBalances() {
        return this._call<[], UserBalance[]>("getUserBalances");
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

export class Plugin {
    readonly live: Live;
    readonly transfer: Transfer;
    readonly settings: Settings;
    readonly issuer: Issuer;
    readonly queries: Queries;
    readonly helpers: Helpers;
    readonly authorized: Authorized;

    constructor(readonly service: Account) {
        this.live = new Live();
        this.transfer = new Transfer();
        this.settings = new Settings();
        this.issuer = new Issuer();
        this.queries = new Queries();
        this.helpers = new Helpers();
        this.authorized = new Authorized();

        const instances = [
            this.live,
            this.transfer,
            this.settings,
            this.issuer,
            this.queries,
            this.helpers,
            this.authorized,
        ] as PluginInterface[];

        for (const instance of instances) {
            Object.assign(instance, { _service: service });
        }
    }
}
