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
    untransferable: boolean;
    unrecallable: boolean;
    policyLocked: boolean;
    issued: Decimal;
    burned: Decimal;
    maxIssued: Decimal;
    /** The service asked before this token's actions; empty for none. */
    policy: string;
    policyOverrides: boolean;
    /** Hex sha-256 of the icon; empty for none. */
    iconHash: string;
};

/** A token on the issuer's page. */
export type OwnedToken = {
    token: TokenInfo;
    /** Ownership waits for the user to accept it (`acceptOwnership`). */
    ownershipPending: boolean;
};

export type Balance = {
    tokenId: TID;
    amount: Decimal;
};

export type PendingTransfer = {
    tokenId: TID;
    creditor: string;
    debitor: string;
    amount: Decimal;
};

/**
 * Tokens `custodian` (normally a service, such as an exchange) holds for
 * `account`. The custodian controls them; the account can see them.
 */
export type Held = {
    custodian: string;
    account: string;
    tokenId: TID;
    amount: Decimal;
};

export type TokenSetting = {
    tokenId: TID;
    /** Credits of this token arrive directly. There is no general one. */
    autoAccept: boolean;
    keepZero: boolean;
};

export type Wallet = {
    user: string;
    block: number;
    /** The token the network charges in; 0 if none is set. */
    sysToken: TID;
    tokens: TokenInfo[];
    balances: Balance[];
    pending: PendingTransfer[];
    keepZero: boolean;
    tokenSettings: TokenSetting[];
    /** What others hold for the user. */
    heldForMe: Held[];
    /** What the user, as a custodian, holds for others. */
    holding: Held[];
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
    | "uncredited"
    | "rejected"
    | "held"
    | "released";

export type Activity = {
    cursor: string;
    kind: string;
    tokenId: TID;
    /** For held and released: the custodian. */
    account: string;
    /** For held and released: the account the tokens are held for. */
    counterparty: string;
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

export type TokenFlag = "untransferable" | "unrecallable" | "policy-locked";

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

    get send() {
        return this._call<
            [tokenId: TID, to: Account, amount: Decimal, memo: string]
        >("send");
    }

    get accept() {
        return this._call<
            [tokenId: TID, creditor: Account, amount: Decimal, memo: string]
        >("accept");
    }

    get decline() {
        return this._call<[tokenId: TID, creditor: Account, memo: string]>(
            "decline",
        );
    }

    get cancel() {
        return this._call<
            [tokenId: TID, debitor: Account, amount: Decimal, memo: string]
        >("cancel");
    }

    get burn() {
        return this._call<[tokenId: TID, amount: Decimal, memo: string]>(
            "burn",
        );
    }
}

class Settings extends PluginInterface {
    protected override readonly _intf = "settings" as const;

    get setKeepZero() {
        return this._call<[enabled: boolean]>("setKeepZero");
    }

    get setTokenAutoAccept() {
        return this._call<[tokenId: TID, enabled: boolean]>(
            "setTokenAutoAccept",
        );
    }

    get clearTokenSettings() {
        return this._call<[tokenId: TID]>("clearTokenSettings");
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

    get setPolicy() {
        return this._call<[tokenId: TID, policy: string]>("setPolicy");
    }
}

class Queries extends PluginInterface {
    protected override readonly _intf = "queries" as const;

    get token() {
        return this._call<[tokenId: TID], TokenInfo | undefined | null>(
            "token",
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

export class Plugin {
    readonly live: Live;
    readonly transfer: Transfer;
    readonly settings: Settings;
    readonly issuer: Issuer;
    readonly queries: Queries;
    readonly authorized: Authorized;

    constructor(readonly service: Account) {
        this.live = new Live();
        this.transfer = new Transfer();
        this.settings = new Settings();
        this.issuer = new Issuer();
        this.queries = new Queries();
        this.authorized = new Authorized();

        const instances = [
            this.live,
            this.transfer,
            this.settings,
            this.issuer,
            this.queries,
            this.authorized,
        ] as PluginInterface[];

        for (const instance of instances) {
            Object.assign(instance, { _service: service });
        }
    }
}
