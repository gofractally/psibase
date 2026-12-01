import { PluginInterface } from "@shared/hooks/plugin-function";
import { Account } from "@shared/lib/schemas/account";

// The part of packages/user/Symbol/plugin/wit/world.wit that a token's
// owner uses: which symbols they hold, and putting one on a token of the
// `tokens2` service or taking it off.

/** What it takes to buy a symbol now. */
export type SymbolQuote = {
    /** It exists already: it cannot be bought. */
    taken: boolean;
    /** Symbols of this many letters are for sale, and this is one. */
    onSale: boolean;
    /** The price now, in the smallest unit of `tokenId`, as digits. */
    price: string;
    /** The token symbols are sold for, which the price is in; 0 if the symbol service has named none. */
    tokenId: number;
    /** The symbol service takes payment in that token. */
    open: boolean;
};

/** The type of what a buyer pays in to at the symbol service. */
export const SYMBOL_PAYMENT = 16;

class Api extends PluginInterface {
    protected override readonly _intf = "api" as const;

    /**
     * The symbols `user` could put on a token: those they hold, or have
     * been offered, that are on no token. Lower case ("cfe").
     */
    get freeSymbols() {
        return this._call<[user: Account], string[]>("freeSymbols");
    }

    /** Puts a symbol the user holds on a token the user owns. */
    get assign() {
        return this._call<[tokenId: number, symbol: string]>("assign");
    }

    /** Takes the symbol off a token the user owns; they hold it again. */
    get unassign() {
        return this._call<[tokenId: number]>("unassign");
    }

    /** What a symbol would cost to buy now, and whether it can be. */
    get quote() {
        return this._call<[symbol: string], SymbolQuote>("quote");
    }

    /**
     * Buys a symbol and puts it on a token the user owns, for at most
     * `maxPrice` (digits, smallest unit), out of what the user has paid in
     * to the symbol service.
     */
    get buyForToken() {
        return this._call<[tokenId: number, symbol: string, maxPrice: string]>(
            "buyForToken",
        );
    }
}

export class Plugin {
    readonly api: Api;

    constructor(readonly service: Account) {
        this.api = new Api();
        Object.assign(this.api, { _service: service });
    }
}
