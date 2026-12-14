// WHAT THE LIST OF INVITES SAYS, row by row: the words and which presses a
// row offers, worked out from what the plugin answered. Nothing here asks
// anything or draws; main.ts draws it.
//
// WHO AN INVITE IS FOR (`whom`) is the inviter's own note, kept by the
// plugin ON THIS DEVICE and nowhere else (client-plugin/api: `Invite.whom`).
// An invite made on another device has none here. "In contacts" is what the
// Contacts app told this device when the inviter added the account from
// here; Contacts tells no app its list, so until then "Add to contacts" is
// offered, and Contacts' own page says so where the account is one already.

/** An invite, as the plugin gives it (client-plugin/api/src/lib.rs). */
export type Invite = {
    id: number;
    address: string;
    fuel: string;
    gift: string;
    label: string;
    favor: string;
    favor_symbol: string;
    state: string;
    account: string;
    expires: number;
    reclaimable: boolean;
    secret: string;
    whom: string;
    in_contacts: boolean;
};

/** The most characters of a label: the plugin's `MAX_WHOM`. */
export const MAX_WHOM = 40;

/** A label as it is kept (one line, no spaces around it); undefined: it cannot be one. */
export const cleanWhom = (text: string): string | undefined => {
    const whom = text.trim();
    // eslint-disable-next-line no-control-regex
    return [...whom].length > MAX_WHOM || /[\u0000-\u001f\u007f-\u009f]/.test(whom) ? undefined : whom;
};

/** "100 PSI fuel · 100 PSI gift" */
export const gives = (invite: Pick<Invite, "fuel" | "gift" | "label">) =>
    [invite.fuel !== "0" ? `${invite.fuel} ${invite.label} fuel` : "", invite.gift !== "0" ? `${invite.gift} ${invite.label} gift` : ""].filter(Boolean).join(" · ");

export type Row = {
    /** The state, as the chain has it: the row's badge. */
    badge: string;
    /** The first line. */
    title: string;
    /** The small line under it. */
    about: string;
    /** "add": Add to contacts. "known": In contacts (a link to the contact). "": neither (nobody was made). */
    contact: "add" | "known" | "";
    /** The label's own press: "Add a label", or "Edit label". */
    labels: string;
    /** The presses the invite itself offers, in order. */
    link: boolean;
    cancel: boolean;
    takeBack: boolean;
};

/**
 * What the acceptance page says under "Favor from @inviter" (accept.ts). A FAVOR IS NEVER SPOKEN OF AS SOMETHING
 * OWED, not even to say that it is not: it is good will on record, binding nobody, that should balance out.
 */
export const FAVOR_AT_ACCEPT = "A record of good will. It binds nobody; good will should balance out in time.";

/** One row of "Your invites". `day`: how a time (seconds since 1970) is said. */
export const rowOf = (invite: Invite, day: (seconds: number) => string): Row => {
    const { whom, state, account } = invite;
    const given = gives(invite);
    const used = state === "used" && !!account;
    const ranOut = state !== "open" && state !== "used" && state !== "cancelled";
    // WITH A LABEL the first line is the person: "For Mom · waiting", "Mom is @newaccount". Without one it is
    // what the invite gives, as before.
    const title = !whom ? given : used ? `${whom} is @${account}` : state === "open" ? `For ${whom} · waiting` : ranOut ? `For ${whom} · ran out unused` : `For ${whom}`;
    const lead = whom && given ? `${given}. ` : "";
    const about =
        state === "used"
            ? `${whom ? lead : `Made @${account}. `}A favor of ${invite.favor} ${invite.favor_symbol} is on record.`
            : state === "open"
              ? `${lead}Good until ${day(invite.expires)}${invite.secret ? "" : ". Its link was made on another device."}`
              : invite.reclaimable
                ? `${lead}Ran out unused. Its fuel and gift can be taken back.`
                : state === "expired"
                  ? `${lead}Ran out unused. Its fuel and gift were taken back.`
                  : "Cancelled. Its fuel and gift went back to your invite deposit.";
    return {
        badge: state,
        title,
        about,
        // (Only an invite that made an account has anybody to add. One that ran out or was taken back: no button.)
        contact: used ? (invite.in_contacts ? "known" : "add") : "",
        // (A cancelled invite is removed, and its label with it: nothing to note.)
        labels: state === "cancelled" ? "" : whom ? "Edit label" : "Add a label",
        link: state === "open" && !!invite.secret,
        cancel: state === "open",
        takeBack: invite.reclaimable,
    };
};

/** Where "In contacts" leads: that contact, in the Contacts app. A plain link: in the dock the dock shows Contacts in its frame. */
export const contactAddress = (account: string, here: { protocol: string; host: string }) =>
    `${here.protocol}//contacts.${here.host.slice(here.host.indexOf(".") + 1)}/?contact=${encodeURIComponent(account)}`;
