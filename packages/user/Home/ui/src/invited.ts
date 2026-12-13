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
// it is given names no account. So it asks whether the invite made THIS
// account, by name (`made(id, account)`): it is told nothing it did not say.
//
// (The same few lines are in the three apps whose welcome pages speak of
// the inviter: Profiles, Contacts, Favor, each `ui/src/invited.ts`.)

/** What the invite gave the account, as the service writes the amounts, with the token's name. */
export type Invited = { inviter: string; fuel: string; gift: string; favor: string };

type Record = { state: string; inviter: string; fuel: string; gift: string; favor: string; favorSymbol: string; label: string };

const ACCOUNT = /^[a-z][a-z0-9-]{0,17}$/;
/** "100.0000" of "PSI": "100 PSI". Nothing: "". */
export const amountOf = (amount: string, symbol: string) => (amount ? `${amount.includes(".") ? amount.replace(/0+$/, "").replace(/\.$/, "") : amount} ${symbol}`.trim() : "");

/** The record bears the claim out: a used invite, that made `account` (`made`: the invite service's word for it), paid for by `inviter`. */
export const bornOut = (record: Partial<Record> | null | undefined, made: boolean | null | undefined, inviter: string, account: string): record is Record =>
    !!record && !!account && inviter !== account && record.state === "used" && made === true && record.inviter === inviter;

/** The invite `id` (base 36), if it is the one by which `inviter` invited `account`; undefined if not, or if it cannot be told. */
export const invitedBy = async (inviter: string | null | undefined, id: string | null | undefined, account: string): Promise<Invited | undefined> => {
    if (!inviter || !id || !account || !ACCOUNT.test(inviter) || !ACCOUNT.test(account) || !/^[0-9a-z]{1,7}$/.test(id)) return undefined;
    try {
        const reply = await fetch("/proxy/invite/graphql", {
            method: "POST",
            headers: { "Content-Type": "application/graphql" },
            body: `{ giftInvite(id: ${parseInt(id, 36)}) { state inviter fuel gift favor favorSymbol label } made(id: ${parseInt(id, 36)}, account: "${account}") }`,
            cache: "no-store",
        });
        if (!reply.ok) return undefined;
        const data = ((await reply.json()) as { data?: { giftInvite?: Record | null; made?: boolean | null } }).data;
        const record = data?.giftInvite;
        if (!bornOut(record, data?.made, inviter, account)) return undefined;
        return { inviter, fuel: amountOf(record.fuel, record.label), gift: amountOf(record.gift, record.label), favor: amountOf(record.favor, record.favorSymbol) };
    } catch {
        return undefined;
    }
};
