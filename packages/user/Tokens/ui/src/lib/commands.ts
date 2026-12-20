// THE WALLET'S COMMANDS: everything a page of the wallet does that ends in
// a transaction, given AS THE ACCOUNT THE PAGE WAS DRAWN FOR
// (gofractally/psibase#2390).
//
// A page of the wallet shows one account. The wallet may meanwhile have
// been entered as another (a switch in another tab), and a form filled in
// under the first name would be sent by the second. So a command is given
// to the wallet's client plugin through the library's bound call
// (`account.callAs`), with the name the page that gives it was drawn for:
// the supervisor makes it as that account or not at all, and the page gets
// an `AccountChangedError` whose words it shows ("You are now signed in as
// bob. Nothing was done.").
//
// Each command here is one method of the client plugin
// (Tokens/client-plugin/src/plugin.rs), with the values a page hands it in
// the order the pages always have and the names the plugin takes them by.
// What the wallet READS is not here: it is drawn from the legacy plugin
// and the live wallet as before, and is refused by itself when it is
// another account's (hooks/use-live-wallet.ts).
//
// NOT HERE: standing permissions (allowing one, taking one back), which
// are the plugin's own rows on this device and make no transaction
// (hooks/use-standing.ts).
//
// A TAG is its decimal digits on the page ("0": none; lib/addresses.ts)
// and is handed to the plugin as `tagArg` writes it, exactly.
import { type Tag, NO_TAG, tagArg } from "./addresses";
import { thisApp } from "./host";
import { account } from "@psibase/common-lib";

export type Command<P extends unknown[]> = {
    /** The client plugin's method. */
    readonly method: string;
    /** Its arguments by name, from what a page hands in. */
    readonly args: (params: P) => object;
};

const command = <P extends unknown[]>(
    method: string,
    args: (...params: P) => object,
): Command<P> => ({ method, args: (params) => args(...params) });

type TID = number;
type Decimal = string;

/** Where funds are: `trustee` holds them for `beneficiary`. */
export type AddressArg = {
    trustee: string;
    beneficiary: string;
    kind: number;
    tag: Tag;
};

/** An escrow's terms, each as a plain yes or no. */
export type TermsArg = {
    trusteeWithdraws: boolean;
    beneficiaryWithdraws: boolean;
    strangersDeposit: boolean;
    keptAtZero: boolean;
    allOrNothing: boolean;
};

/** An account's own balance, as an address. */
export const ownAddress = (account: string): AddressArg => ({
    trustee: account,
    beneficiary: account,
    kind: 0,
    tag: NO_TAG,
});

/** An address as the client plugin takes it (it writes `name` itself). */
const address = (a: AddressArg) => ({
    trustee: a.trustee,
    beneficiary: a.beneficiary,
    kind: a.kind,
    tag: tagArg(a.tag),
    name: "",
});

export const commands = {
    send: command(
        "send",
        (
            token: TID,
            to: string,
            amount: Decimal,
            memo: string,
            requireAck: boolean,
        ) => ({ token, to, amount, memo, require_ack: requireAck }),
    ),
    // A waiting transfer is settled whole: the amount a page shows with it
    // is not the plugin's to be told. Each of the three is a transfer of
    // its own, with the memo of whoever makes it (empty: nothing said).
    //
    // THE FIRST PAYMENT OF A TOKEN: where the account has not accepted the
    // token itself, `accept` sends the acceptance of the token and then
    // the claim in ONE transaction (the plugin looks; a page need not
    // say). A page shows the issuer's terms before it offers this.
    accept: command(
        "accept",
        (
            token: TID,
            creditor: string,
            tag: Tag,
            _amount: Decimal,
            memo: string = "",
        ) => ({ token, creditor, tag: tagArg(tag), memo }),
    ),
    // EVERY transfer that waits for the account and can be accepted as it
    // is, in ONE transaction (gofractally/psibase#2549): `token` 0 is
    // every token, else that token's rows only. Which rows is the
    // plugin's to say (those it holds), and its `accept_all_form` is what
    // a page shows first.
    acceptAll: command("accept_all", (token: TID) => ({ token })),
    decline: command(
        "decline",
        (
            token: TID,
            creditor: string,
            tag: Tag,
            _amount: Decimal,
            memo: string = "",
        ) => ({ token, creditor, tag: tagArg(tag), memo }),
    ),
    cancel: command(
        "cancel",
        (
            token: TID,
            debitor: string,
            tag: Tag,
            _amount: Decimal,
            memo: string = "",
        ) => ({ token, debitor, tag: tagArg(tag), memo }),
    ),
    deposit: command(
        "deposit",
        (
            token: TID,
            custodian: string,
            kind: number,
            amount: Decimal,
            memo: string,
        ) => ({ token, custodian, kind, amount, memo }),
    ),
    withdraw: command(
        "withdraw",
        (
            token: TID,
            custodian: string,
            kind: number,
            tag: Tag,
            amount: Decimal,
        ) => ({ token, custodian, kind, tag: tagArg(tag), amount }),
    ),
    burn: command("burn", (token: TID, amount: Decimal, memo: string) => ({
        token,
        amount,
        memo,
    })),
    // Accepting a token: agreeing to its issuer's terms. Once.
    acceptToken: command("accept_token", (token: TID) => ({ token })),
    setTokenState: command(
        "set_token_state",
        (token: TID, state: "ask" | "accept" | "reject") => ({ token, state }),
    ),
    // The account that creates a token is its issuer, for good. Whether
    // it may read every balance and transfer of the token is said here or
    // never.
    // It is created with the name its issuer gives it ("gold": the
    // token is then called `<issuer>.gold`), which is never changed.
    // `name` is the text as typed: the plugin reads it (in small letters)
    // and refuses, in its own words, a text that is no name.
    // `mayProxy` (0 for none): the groups of its actions the issuer's own
    // contract may come to run, said here or never.
    create: command(
        "create_named",
        (
            name: string,
            precision: number,
            maxIssued: Decimal,
            issuerSeesAll: boolean,
            mayProxy: number,
        ) => ({
            name,
            precision,
            max_issued: maxIssued,
            issuer_sees_all: issuerSeesAll,
            may_proxy: mayProxy,
        }),
    ),
    // The record of every transfer of a token whose issuer sees all, kept
    // for its issuer: turned on (it lists the transfers made from then
    // on) or off. The issuer's.
    setHistory: command("set_history", (token: TID, on: boolean) => ({
        token,
        on,
    })),
    // A token's icon: the image's bytes and its type. THE PLUGIN DOES THE
    // STORING: it keeps the image in the account's own files (the Files
    // app, which asks the person once to let the wallet keep files) and
    // then gives the token the stored image's handle. The page stores
    // nothing and names no address. (At the plugin's door a run of bytes
    // is its hex digits in a text, as every page hands bytes over: a list
    // of numbers is refused there.)
    setIcon: command(
        "set_icon",
        (token: TID, image: Uint8Array, mime: string) => ({
            token,
            image: Array.from(image, (byte) =>
                byte.toString(16).padStart(2, "0"),
            ).join(""),
            mime,
        }),
    ),
    // The issuer names a token it created without a name: once.
    setIssuerName: command("set_issuer_name", (token: TID, name: string) => ({
        token,
        name,
    })),
    // What the issuer records for an account before it accepts the
    // token: approved, rejected, or nothing any more. Three commands.
    allowHolder: command("allow_holder", (token: TID, account: string) => ({
        token,
        account,
    })),
    denyHolder: command("deny_holder", (token: TID, account: string) => ({
        token,
        account,
    })),
    forgetHolder: command("forget_holder", (token: TID, account: string) => ({
        token,
        account,
    })),
    mint: command("mint", (token: TID, amount: Decimal, memo: string) => ({
        token,
        amount,
        memo,
    })),
    // The issuer's right to transfer out of any address of its token (what
    // was "recall"): destroyed, or into the issuer's own balance.
    take: command(
        "take",
        (
            token: TID,
            from: AddressArg,
            amount: Decimal,
            memo: string,
            destroy: boolean,
        ) => ({ token, from: address(from), amount, memo, destroy }),
    ),
    // The issuer freezes or unfreezes an address of its token.
    freeze: command(
        "freeze",
        (token: TID, at: AddressArg, frozen: boolean) => ({
            token,
            address: address(at),
            frozen,
        }),
    ),
    // A RIGHT THE ISSUER GIVES UP FOR GOOD (taking back, freezing,
    // cancelling), or opening the token to all for good. There is no
    // turning one off again, and no command of the page says "off" for
    // one: the plugin refuses that in words before anything is sent.
    giveUp: command(
        "set_flag",
        (
            token: TID,
            flag:
                | "unrecallable"
                | "unfreezable"
                | "uncancellable"
                | "open-to-all",
        ) => ({ token, flag, enabled: true }),
    ),
    // The one setting an issuer turns on and off: whether it chooses who
    // may hold the token.
    setApprovesHolders: command(
        "set_flag",
        (token: TID, on: boolean) => ({
            token,
            flag: "approves-holders",
            enabled: on,
        }),
    ),
    // Which groups ask the issuer's contract from now on; and giving the
    // right up, for good.
    setProxies: command("set_proxies", (token: TID, proxies: number) => ({
        token,
        proxies,
    })),
    giveUpProxy: command("give_up_proxy", (token: TID, groups: number) => ({
        token,
        groups,
    })),
    // Cancels the issuance, for good: holders lose what they held.
    cancelToken: command("cancel_token", (token: TID, days: number) => ({
        token,
        days,
    })),
    // Removes what is stored of a cancelled token: at most 32 things.
    sweep: command(
        "sweep",
        (
            token: TID,
            rows: AddressArg[],
            holders: string[],
            record: boolean,
        ) => ({ token, rows: rows.map(address), holders, record }),
    ),
    removeIcon: command("remove_icon", (token: TID) => ({ token })),
    // THE RULE between any two addresses, as the signed-in account: a
    // withdrawal from what is held, a deposit into it, a release.
    transfer: command(
        "transfer",
        (
            token: TID,
            from: AddressArg,
            to: AddressArg,
            amount: Decimal,
            memo: string,
        ) => ({ token, from: address(from), to: address(to), amount, memo }),
    ),
    // Places or withdraws the account's own standing order on an address
    // it is a party of.
    setOrder: command(
        "set_order",
        (token: TID, at: AddressArg, on: boolean) => ({
            token,
            address: address(at),
            on,
        }),
    ),
    // WHAT A ROW OF A TOKEN'S GROUPS OFFERS: the plugin's own draft, as
    // the row gave it and with what the user typed into its form, done by
    // the plugin (`place`). The page does not know which action of the
    // service it becomes.
    place: command("place", (draft: object) => ({ draft })),
    // A trustee opens an escrow in its own name before it is funded.
    setUpEscrow: command(
        "set_up_escrow",
        (
            token: TID,
            beneficiary: string,
            kind: number,
            tag: Tag,
            terms: TermsArg,
            order: boolean,
        ) => ({
            token,
            beneficiary,
            kind,
            tag: tagArg(tag),
            terms: {
                trustee_withdraws: terms.trusteeWithdraws,
                beneficiary_withdraws: terms.beneficiaryWithdraws,
                strangers_deposit: terms.strangersDeposit,
                kept_at_zero: terms.keptAtZero,
                all_or_nothing: terms.allOrNothing,
            },
            order,
        }),
    ),
};

/** This page's app, as its host names it: the wallet, whatever it is installed as. */

// A command answers when its transaction was APPLIED, and names the block
// it is in. What the pages read (the legacy plugin's queries) is the chain
// as of the last block that is done, which is one behind at that moment: a
// page that reads again because its command was answered would be shown
// what it saw before. So the answer is held until the node says it reads
// from that block: every answer of the node is stamped with the block it
// was read at (`Psibase-Block`, gofractally/psibase#2357), and a small
// one of this host is asked for. A block is a second; if the
// node does not say within a few, the answer is given as it is (the
// command WAS applied: this wait is only for what is drawn after it).
const HEAD_WAITS_MS = [150, 250, 400, 600, 800, 1000, 1500, 2000];

const readsFrom = async (): Promise<number> => {
    try {
        const reply = await fetch("/common/chainid", { cache: "no-store" });
        const stamp = Number(reply.headers.get("Psibase-Block"));
        return Number.isInteger(stamp) ? stamp : 0;
    } catch {
        return 0;
    }
};

const untilRead = async (block: unknown) => {
    if (typeof block !== "number" || block <= 0) return;
    for (const wait of HEAD_WAITS_MS) {
        if ((await readsFrom()) >= block) return;
        await new Promise((done) => setTimeout(done, wait));
    }
};

/**
 * Gives one command as `shown`, the account the page that gives it was
 * drawn for, and as nobody else. Its answer comes when what the pages read
 * shows what it did.
 */
export const give = async <P extends unknown[]>(
    shown: string,
    cmd: Command<P>,
    params: P,
): Promise<unknown> => {
    const receipt = await account.callAs(
        shown,
        thisApp(),
        cmd.method,
        cmd.args(params),
    );
    await untilRead((receipt as { block?: unknown } | null)?.block);
    return receipt;
};

/** Whether a command was refused because the wallet is not that account's (any more). */
export const isAccountChanged = (error: unknown): error is Error =>
    (error as Error | null)?.name === "AccountChangedError";
