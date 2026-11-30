import { PluginInterface } from "@shared/hooks/plugin-function";
import { Account } from "@shared/lib/schemas/account";

// The part of packages/user/Symbol/plugin/wit/world.wit that a token's
// owner uses: which symbols they hold, and putting one on a token of the
// `tokens2` service or taking it off.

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
}

export class Plugin {
    readonly api: Api;

    constructor(readonly service: Account) {
        this.api = new Api();
        Object.assign(this.api, { _service: service });
    }
}
