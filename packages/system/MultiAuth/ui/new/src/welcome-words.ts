// THE WORDS of the app's first page: its title and its one line, the key points (each a title and what its "i"
// opens: two short sentences at the most), and the write-up the page links to ("How it works"). welcome.ts draws
// them and writes no sentence of its own.
//
// EVERY STATEMENT HERE IS OF WHAT IS BUILT, and names where (paths from packages/). WHERE ONE IS NOT ON THE MAIN
// BRANCH YET, THE LINE SAYS SO, and which sentence leans on it:
//   an account made with nobody added, which     system/AuthDelegate/service-rs/src/lib.rs (the one-owner service's
//   only its maker runs                          own `newAccount`), on the main branch today
//   an account made with people added            system/MultiAuth/service/src/lib.rs (the shared-account service's
//                                                `newAccount`)
//   what an account of one person sends goes     NOT ON THE MAIN BRANCH YET: draft PR 2626 (the owned account's
//   out at that person's own press               direct send); PR 3056 is the same for a shared account whose
//                                                one member alone satisfies it. ONE SENTENCE LEANS ON IT: the second
//                                                of the write-up's "An account of your own"
//   people are added later on the account's      the shared-account service (`inviteMembers`, `setRecord`) and
//   page                                         system/AuthSig/ui/site/main.js (People), for a shared account.
//                                                THAT A SECOND PERSON TURNS AN ACCOUNT WITH ONE OWNER INTO A SHARED
//                                                ACCOUNT, AND THE LAST BUT ONE LEAVING TURNS IT BACK, IS NOT BUILT:
//                                                no sentence says more of it than "Add people later on the account's
//                                                page", and none says what an account is underneath
//   several people, a number of approvals        system/MultiAuth/service/src/lib.rs (the record; `newAccount`)
//   invited, in it once they accept              the same (`newAccount`, `inviteMembers`, `acceptInvite`)
//   View, Propose, Approve                       the same (the levels); system/AuthSig/ui/site/main.js (People)
//   what is done as the account is a proposal    system/MultiAuth/plugin/src/lib.rs (`wrap`); the service's
//                                                `propose`, `approve`, `reject`, `withdraw`, `sendPreApproved`
//   the last approval's press sends it too       system/AuthSig/ui/site/main.js ("Approve and send")
//   seven days                                   the service's `DEFAULT_LIFETIME`, which `newAccount` sets
//   acting as the account, from the account menu user/Home/ui/src/main.ts (Roles), roles-core.ts (an app is told the
//                                                account in use and never the person)
//   who pays                                     the service (the account's own send is billed to the account; a
//                                                member's own acts to the member), the plugin (`send-pre-approved`,
//                                                `pay-and-send`), main.js (the offer)
//   changes of people and of the number          the service (`setRecord`, `inviteMembers`: the control rule)
//   who sees it                                  the service (`public`, false when made); main.js (Public)
//   32 people, 32 open proposals                 the service (`MAX_MEMBERS`, `MAX_OPEN`)
// A statement that stops being so is taken out here, not softened.
//
// WHAT A NAME COSTS is not a statement of this file: the making form shows the figure its hooks hand it.
//
// Words: a person reads "account", "only you", "owners", "approve", "proposal", "fuel". What a thing is made of is
// not said here, nor is anything said the way the people who build it say it among themselves: plain-words.ts has
// the list, and the tests and the picture walk hold every drawn word against it.

/** The welcome's title, and what these accounts are, in one line. */
export const TITLE = "More accounts";
export const LINE = "Yours alone, or run with others.";

/** A drawing: one path, 24 by 24. */
export const PERSON = "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8Zm0 2c-3.3 0-8 1.7-8 4.5V21h16v-2.5c0-2.8-4.7-4.5-8-4.5Z";
/** A person and a plus: one more account. */
export const MORE = "M15 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8Zm0 2c-2.7 0-8 1.4-8 4v2h16v-2c0-2.6-5.3-4-8-4ZM6 10V7H4v3H1v2h3v3h2v-3h3v-2H6Z";
const TWO_OF_THREE =
    "M4.5 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7Zm7.5 0a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7Zm7.5 0a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7Zm0 1.6a1.9 1.9 0 1 1 0 3.8 1.9 1.9 0 0 1 0-3.8Z";
const SWITCH = "M4 7h12.2l-2.6-2.6L15 3l5 5-5 5-1.4-1.4L16.2 9H4V7Zm16 8H7.8l2.6-2.6L9 11l-5 5 5 5 1.4-1.4L7.8 17H20v-2Z";
const DROP = "M12 2.5c-3 4-6 7.2-6 11a6 6 0 0 0 12 0c0-3.8-3-7-6-11Z";

export type Point = { id: string; drawing: string; title: string; more: string };

/** THE PLAIN CASE FIRST: an account of the person's own. */
export const POINTS: Point[] = [
    { id: "own", drawing: PERSON, title: "An account of your own", more: "A second name with its own tokens and apps. Only you run it." },
    { id: "others", drawing: TWO_OF_THREE, title: "Or run it with others", more: "Add owners and set how many must approve, such as 2 of 3." },
    { id: "act", drawing: SWITCH, title: "Act as the account in any app", more: "Choose it in your account menu in Home. Every app then shows the account, not you." },
    { id: "fuel", drawing: DROP, title: "It pays its own way", more: "What the account does uses its own fuel, not yours." },
];

/** A part of a section: a paragraph, or terms each with what it means. */
export type Part = string | { terms: [term: string, means: string][] };
export type Section = { id: string; title: string; parts: Part[] };

export const GUIDE_TITLE = "How it works";

export const GUIDE: Section[] = [
    {
        id: "own",
        title: "An account of your own",
        parts: [
            "Besides the account you sign in with, you can make more. One you make without adding anybody is yours alone. You act for it by yourself; nobody else has to approve. Add owners later on the account's page.",
        ],
    },
    {
        id: "what",
        title: "What a shared account is",
        parts: ["A shared account is an account like any other: it has a name, and it can hold tokens and use apps. What is different is who decides. It has several owners, and it acts only when enough of them approve."],
    },
    {
        id: "making",
        title: "Making one",
        parts: [
            "Choose a name, add the owners, and set how many of them must approve, for example 2 of 3. You are an owner at once. Everybody else is invited, and is an owner once they accept.",
            "While some have not accepted yet, the account needs no more approvals than the owners it has can give. The number rises to what you chose as they accept.",
        ],
    },
    {
        id: "invitations",
        title: "Invitations",
        parts: ["An invitation to you is shown on the first page, with Accept and Decline. Nobody is put into a shared account without accepting."],
    },
    {
        id: "levels",
        title: "What each person may do",
        parts: [
            "Each person in a shared account has one of three levels.",
            {
                terms: [
                    ["View", "Sees what the account sees, in every app. Does nothing as the account."],
                    ["Propose", "Also proposes what the account should do."],
                    ["Approve", "Also approves. These are its owners: only they count toward “2 of 3”."],
                ],
            },
            "The owners you name when you make the account are invited at Approve. Levels are changed on the account's People page.",
        ],
    },
    {
        id: "proposals",
        title: "Proposals",
        parts: [
            "When somebody acts as the account in an app, nothing happens at once. It becomes a proposal, with their reason, and waits on the account's Waiting page. There it is shown in full, and the owners can approve or reject it.",
            "If the proposer is an owner, their own approval is counted already. With enough approvals the proposal goes ahead: whoever gives the last approval sets it going.",
            "The proposer can withdraw a proposal. One that too many owners reject is closed. One that is not approved in time expires: after seven days, in a new shared account.",
        ],
    },
    {
        id: "acting",
        title: "Acting as the account",
        parts: ["Your account menu in Home lists the accounts you can act as. Choose one, and every app shows you the account instead of yourself, until you go back. An app is told the account only, never which of its people is looking."],
    },
    {
        id: "paying",
        title: "Who pays",
        parts: ["Proposing and approving are your own, and use your fuel. What the account does uses the account's fuel. If the account has none, the page offers that you pay that time."],
    },
    {
        id: "changes",
        title: "Changing the owners or the number",
        parts: ["On the account's People page, an owner can add or remove people, change a level, or change how many must approve. Such a change is a proposal too. Somebody who is added is invited first."],
    },
    {
        id: "seen",
        title: "Who sees it",
        parts: ["Who is in a new shared account, and what waits in it, is shown to its people only. They can make the account public on its People page: then anyone signed in sees what a person with View sees, and still only its people act."],
    },
    {
        id: "limits",
        title: "Limits",
        parts: ["A shared account has 32 people at the most, and 32 open proposals at a time."],
    },
];
