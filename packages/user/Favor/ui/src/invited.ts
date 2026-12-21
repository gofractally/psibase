import { typed, written } from "./draw";
import { ACCOUNT } from "./words";
// WHO INVITED THIS ACCOUNT, as the chain says it. An address can name
// anybody as an inviter, so nothing is said of one on an address's word:
// the address names the INVITE too (its id, as its link writes it), and
// the invite's own record is read from the invite service (its `giftInvite`
// read, asked as text through this page's own host). The claim holds when
// that invite was used, the account it made is this one, and the account
// that paid for it is the one named. Anything else, and a record that
// cannot be read, is "nobody known".
//
// WHICH ACCOUNT AN INVITE MADE is told to its inviter alone
// (gofractally/psibase#2532), and this page is not the inviter: the record
// it is given names no account. WHETHER THE INVITE MADE THIS ACCOUNT is
// answered to the account's own session with the invite service, which a
// request through this page's host does not carry: it is asked through
// this app's plugin (`made_by_invite(id)`, which asks the invite app's
// plugin, `made_me`), about who is signed in and nobody the page names.
//
// (The same few lines as the dock's, packages/user/Home/ui/src/invited.ts, and
// as the other welcome pages': Profiles, Contacts, Favor.)

/** What the invite gave the account, as the service writes the amounts, with the token's name. */
export type Invited = { inviter: string; fuel: string; gift: string; favor: string };

type Record = { state: string; inviter: string; fuel: string; gift: string; favor: string; favorSymbol: string; label: string };

/** "100.0000" of "PSI": "100 PSI". Nothing: "". */
export const amountOf = (amount: string, symbol: string) => (amount ? `${amount.includes(".") ? amount.replace(/0+$/, "").replace(/\.$/, "") : amount} ${symbol}`.trim() : "");

/**
 * An invite's FAVOR, written by Favor's one rule for an amount (draw.ts `written`, favor-core's `written`), as the
 * invite's own page writes it. The invite service gives it with every decimal place of the favor's unit
 * ("200.0000" of PSI), so the places are the ones it wrote: "200.00 PSI"; none: "0.00 PSI"; "1.2345": "1.2345 PSI".
 * Nothing, or what is not an amount: "".
 */
export const favorOf = (amount: string, symbol: string) => {
    const places = amount.includes(".") ? amount.length - amount.indexOf(".") - 1 : 0;
    const steps = typed(amount, places);
    return steps === null ? "" : `${written(steps, places)} ${symbol}`.trim();
};

/** The record bears the claim out: a used invite, that made `account` (`made`: the invite service's word for it, to the account itself), paid for by `inviter`. */
export const bornOut = (record: Partial<Record> | null | undefined, made: boolean | null | undefined, inviter: string, account: string): record is Record =>
    !!record && !!account && inviter !== account && record.state === "used" && made === true && record.inviter === inviter;

/** Whether the invite with this number made the signed-in account: this app's plugin's `made_by_invite`. */
export type Made = (id: number) => Promise<boolean>;

/** The invite `id` (base 36), if it is the one by which `inviter` invited `account` (who is signed in); undefined if not, or if it cannot be told. */
export const invitedBy = async (inviter: string | null | undefined, id: string | null | undefined, account: string, made: Made): Promise<Invited | undefined> => {
    if (!inviter || !id || !account || !ACCOUNT.test(inviter) || !ACCOUNT.test(account) || !/^[0-9a-z]{1,7}$/.test(id)) return undefined;
    try {
        const number = parseInt(id, 36);
        const [reply, mine] = await Promise.all([
            fetch("/proxy/invite/graphql", {
                method: "POST",
                headers: { "Content-Type": "application/graphql" },
                body: `{ giftInvite(id: ${number}) { state inviter fuel gift favor favorSymbol label } }`,
                cache: "no-store",
            }),
            made(number),
        ]);
        if (!reply.ok) return undefined;
        const record = ((await reply.json()) as { data?: { giftInvite?: Record | null } }).data?.giftInvite;
        if (!bornOut(record, mine, inviter, account)) return undefined;
        return { inviter, fuel: amountOf(record.fuel, record.label), gift: amountOf(record.gift, record.label), favor: favorOf(record.favor, record.favorSymbol) };
    } catch {
        return undefined;
    }
};
