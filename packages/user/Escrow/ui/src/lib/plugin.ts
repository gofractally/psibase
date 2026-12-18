// The escrow's plugin (packages/user/Escrow/plugin/wit/world.wit), as this
// page calls it.
import { PluginInterface } from "@shared/hooks/plugin-function";

/** A ticket's number (`ticketNumber`): a 64-bit number, as the plugin takes it. */
type Ticket = bigint;
type Decimal = string;

class Agents extends PluginInterface {
    protected override readonly _intf = "agents" as const;

    get register() {
        return this._call<[description: string]>("register");
    }
    get unregister() {
        return this._call<[]>("unregister");
    }
}

class Deals extends PluginInterface {
    protected override readonly _intf = "deals" as const;

    /**
     * One transaction: the buyer's set-aside and the escrow's pull.
     * Answers the seed it was given: the escrow gives the ticket its
     * number, and the page finds the ticket by the account and the seed.
     */
    get openDeal() {
        return this._call<
            [
                seller: string,
                agent: string,
                tokenId: number,
                amount: Decimal,
                termSeconds: number,
                memo: string,
                seed: number,
            ],
            number
        >("openDeal");
    }
    /** `amount` empty: all that is held. */
    get release() {
        return this._call<[ticket: Ticket, amount: Decimal, memo: string]>(
            "release",
        );
    }
    get refund() {
        return this._call<[ticket: Ticket, amount: Decimal, memo: string]>(
            "refund",
        );
    }
    get dispute() {
        return this._call<[ticket: Ticket, memo: string]>("dispute");
    }
    get resolve() {
        return this._call<
            [ticket: Ticket, toSeller: Decimal, toBuyer: Decimal, memo: string]
        >("resolve");
    }
    get propose() {
        return this._call<
            [ticket: Ticket, toSeller: Decimal, toBuyer: Decimal, memo: string]
        >("propose");
    }
    get withdrawProposal() {
        return this._call<[ticket: Ticket, memo: string]>("withdrawProposal");
    }
    get accept() {
        return this._call<
            [ticket: Ticket, toSeller: Decimal, toBuyer: Decimal, memo: string]
        >("accept");
    }
    get claim() {
        return this._call<[ticket: Ticket, memo: string]>("claim");
    }
    get reclaim() {
        return this._call<[ticket: Ticket, memo: string]>("reclaim");
    }
    get collect() {
        return this._call<[ticket: Ticket]>("collect");
    }
    /** What the user set aside for the escrow in a token and opened no deal with. */
    get setAsideRows() {
        return this._call<
            [tokenId: number],
            { seed: bigint; amount: Decimal }[]
        >("setAsideRows");
    }
    /** Takes all of such a row back into the user's balance. */
    get takeBack() {
        return this._call<[tokenId: number, seed: bigint]>("takeBack");
    }
    get finish() {
        return this._call<[ticket: Ticket]>("finish");
    }
    get abandon() {
        return this._call<[ticket: Ticket, memo: string]>("abandon");
    }
}

class Authorized extends PluginInterface {
    protected override readonly _intf = "authorized" as const;

    get graphql() {
        return this._call<[query: string], string>("graphql");
    }
}

const of = <T extends PluginInterface>(intf: T): T =>
    Object.assign(intf, { _service: "escrow" });

export const escrow = {
    agents: of(new Agents()),
    deals: of(new Deals()),
    authorized: of(new Authorized()),
};
