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
// request through this page's host does not carry: the dock asks the
// invite app's plugin through its one supervisor (`made_me(id)`, main.ts),
// about who is signed in and nobody the page names.
//
// (The same few lines are in the three apps whose welcome pages speak of
// the inviter: Profiles, Contacts, Favor, each `ui/src/invited.ts`; they
// ask their own plugin, `made_by_invite`. Theirs hold who paid by comparing
// the record's text with the name they were given, which is right as long
// as the invite service says the registered name; here it is held by
// number: `bornOut`.)

/** What the invite gave the account, as the service writes the amounts, with the token's name. */
import { accountNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { throughHome } from "./asks";
import { sameAccount } from "./enter-ask";

/**
 * `fromHost`: a HOST's sign-up made the invite, not a person (the invite's record). `inviter` is then the account
 * that host signs people up as: nobody to name to the newcomer, and no favor came of it.
 */
export type Invited = { inviter: string; fuel: string; gift: string; favor: string; fromHost: boolean };

type Record = { state: string; inviter: string; fuel: string; gift: string; favor: string; favorSymbol: string; label: string; fromHost?: boolean };

const ACCOUNT = accountNamePattern;
/** "100.0000" of "psi": "100 psi". Nothing: "". */
export const amountOf = (amount: string, label: string) => (amount ? `${amount.includes(".") ? amount.replace(/0+$/, "").replace(/\.$/, "") : amount} ${label}`.trim() : "");

/**
 * The record bears the claim out: a used invite, that made `account` (`made`: the invite service's word for it, to
 * the account itself), paid for by `inviter`.
 *
 * WHO PAID IS HELD BY NUMBER, AND NO TWO TEXTS ARE COMPARED (`sameAccount`: the tree's one codec,
 * packages/shared-ui/lib/account-codec.ts). An account is a number. A name with no short number has a hash for
 * one, and the text of that number is `#` and thirteen letters, never the name: a record that says its inviter so
 * is the same account as the name, and was held to be another's while the two were compared as text
 * (gofractally/psibase#3157: whoever such an inviter invited was started no welcome at all). The invite service
 * says the registered name; either way of saying an account is one account here.
 *
 * WHO IS NAMED, to the welcome's pages and by them to the person, is the name the address gave: that it is this
 * record's inviter is what was just held. The text of a number is never passed on as a name.
 */
export const bornOut = (record: Partial<Record> | null | undefined, made: boolean | null | undefined, inviter: string, account: string): record is Record =>
    !!record && !!account && !sameAccount(inviter, account) && record.state === "used" && made === true && typeof record.inviter === "string" && sameAccount(record.inviter, inviter);

/** Whether the invite with this number made the signed-in account: the invite app's plugin's `made_me`, asked by the dock. */
export type Made = (id: number) => Promise<boolean>;

/** The invite `id` (base 36), if it is the one by which `inviter` invited `account` (who is signed in); undefined if not, or if it cannot be told. */
export const invitedBy = async (inviter: string | null | undefined, id: string | null | undefined, account: string, made: Made): Promise<Invited | undefined> => {
    if (!inviter || !id || !account || !ACCOUNT.test(inviter) || !ACCOUNT.test(account) || !/^[0-9a-z]{1,7}$/.test(id)) return undefined;
    try {
        const number = parseInt(id, 36);
        // (Asked for the account that is signed in: asks.ts has no address for anybody else.)
        const address = throughHome(account, "invite", "/graphql");
        if (!address) return undefined;
        const [reply, mine] = await Promise.all([
            fetch(address, {
                method: "POST",
                headers: { "Content-Type": "application/graphql" },
                body: `{ giftInvite(id: ${number}) { state inviter fuel gift favor favorSymbol label fromHost } }`,
                cache: "no-store",
            }),
            made(number),
        ]);
        if (!reply.ok) return undefined;
        const record = ((await reply.json()) as { data?: { giftInvite?: Record | null } }).data?.giftInvite;
        if (!bornOut(record, mine, inviter, account)) return undefined;
        return { inviter, fuel: amountOf(record.fuel, record.label), gift: amountOf(record.gift, record.label), favor: amountOf(record.favor, record.favorSymbol), fromHost: record.fromHost === true };
    } catch {
        return undefined;
    }
};
