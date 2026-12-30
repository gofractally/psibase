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
    /**
     * The favor on record once the invite is used: the bare number of steps, in digits, and "" where there is none
     * (a host's sign-up; an invite of a network with no favor service). Never drawn: a row says THAT a favor is on
     * record (`hasFavor`), and wording the steps is Favor's own.
     */
    favor: string;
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

/** "100 psi fuel · 100 psi gift" */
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

/**
 * Whether an invite's record holds a favor, from the bare steps the plugin and the invite's own document give
 * (digits; "": none). DECIDED ON THE TEXT: digits only, one of them above zero. No number is made of the steps: they
 * can be more than a number of this language holds whole. Anything else (a decimal, a unit's letters, a sign, a
 * space) is no favor here, and the page says nothing of one.
 */
export const hasFavor = (favor: string): boolean => /^[0-9]+$/.test(favor) && /[1-9]/.test(favor);

// ------------------------------------------------- the acceptance page
//
// AN INVITE IS A PERSON'S OR A HOST'S (the invite's record: `fromHost`, read from the invite service). A person's
// names them, and a favor comes of it where its record holds one. A HOST'S is what a network's own sign-up gives
// everyone it lets in: it names THE HOST, as the visitor's address shows it, never the account that host signs
// people up as, and nothing is said of a favor, because there is none (the person may not even have the Favor app).

/**
 * The host's name as the visitor reaches it: the network's own host name, from this page's address
 * (`invite.<network>[:port]`), the port left out of the words.
 * (If Hosts comes to keep a listing or display name for a host, that is the source: read it here.)
 */
export const hostNameOf = (pageHost: string): string =>
    pageHost
        .replace(/:\d+$/, "")
        .split(".")
        .slice(1)
        .join(".");

/** What a HOST's invite gives, in one sentence; the amounts as the record writes them ("100 psi"; "": none). */
export const hostGives = (host: string, gift: string, fuel: string): string =>
    gift && fuel
        ? `A welcome gift from ${host}: ${gift}, and ${fuel} of fuel to get started.`
        : gift
          ? `A welcome gift from ${host}: ${gift}.`
          : fuel
            ? `From ${host}: ${fuel} of fuel to get started.`
            : "";

/** The page's first line. `account`: whose picture and @name lead it ("": nobody's). `title`: what the page says of the invite's state. */
export const headOf = (fromHost: boolean, inviter: string, state: string, title: string, network: string): { account: string; words: string } => {
    if (fromHost && state !== "unknown") return { account: "", words: title.startsWith("has invited you") ? `Welcome to ${network}` : title === "invited you" ? `An invitation to ${network}` : title };
    return inviter && state !== "unknown" ? { account: inviter, words: title } : { account: "", words: title };
};

/**
 * The rows under the first line: what the invite gives, and for a person's invite the favor that comes of it WHERE
 * ITS RECORD HOLDS ONE (`hasFavor`). That row says that there is a favor and from whom, and no amount: the steps are
 * of a unit of Favor's own. Where the record holds none (a network with no favor service is one case) there is no
 * such row. A host's has no rows: `hostGives` says it.
 */
export const giveRows = (fromHost: boolean, record: { inviter: string; fuel: string; gift: string; favor: string }): { name: string; note: string; amount: string }[] =>
    fromHost
        ? []
        : [
              ...(record.fuel ? [{ name: "Fuel to get started", note: "", amount: record.fuel }] : []),
              ...(record.gift ? [{ name: "Welcome gift", note: "", amount: record.gift }] : []),
              ...(hasFavor(record.favor) ? [{ name: `Favor from @${record.inviter}`, note: FAVOR_AT_ACCEPT, amount: "" }] : []),
          ];

/**
 * THE INVITATION'S PREPAID FUEL DID NOT COVER CREATING THE ACCOUNT, twice. A person's invite: only its maker can do
 * anything about it, and they are named. A HOST's: nobody invited, and there is nobody to ask; the sign-up is started
 * again, which makes a new invitation.
 */
export const outOfFuel = (fromHost: boolean, inviter: string): string =>
    fromHost
        ? "The account was not created: the fuel that comes with this sign-up did not cover the cost. Start the sign-up again."
        : `The account was not created: the fuel this invitation carries for creating it did not cover the cost. Ask ${inviter ? `@${inviter}` : "whoever invited you"} for a new invitation.`;

/**
 * One row of "Your invites". `day`: how a time (seconds since 1970) is said. Of a used invite whose record holds a
 * favor (`hasFavor`) the row says that one is on record, and no amount.
 */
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
            ? `${whom ? lead : `Made @${account}. `}${hasFavor(invite.favor) ? "A favor is on record." : ""}`.trim()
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
