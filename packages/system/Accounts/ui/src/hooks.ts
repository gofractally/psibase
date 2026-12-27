// THE ONE CONTRACT between the Accounts page and whatever answers it.
//
// Everything the page shows and does goes through an `AccountsHooks` and
// through nothing else. There are two: `hooks-live.ts` (the accounts
// service's client plugin, packages/system/Accounts/client-plugin) and
// `hooks-dummy.ts` (sample data in memory: the mock and the unit tests).
// Which one a build has is the build's choice (`#hooks`); the page never
// asks. The terminal view keeps the same contract in Rust (cli-view/src/model.rs).
//
// THE FLOW IS ONE WAY. What the page SHOWS it WATCHES: a `watch…` is opened
// once and hands the page every answer, now and again whenever what it
// selects changes (a `Live` item). What the person DOES is an INTENT
// (`answerRequest`, `distrust`, `changeSlot`, `saveAbout`): it resolves when
// it was taken or rejects with the reason, and answers nothing to draw: what
// became of it comes as the next item of a watch. THERE IS NO READ: no hook
// answers what something is now, and the page never asks again because
// something changed.
//
// The records of another app's request are the plugin's own
// (accounts_client_api), field for field.
//
// WHAT ACCOUNTS DOES ITSELF IS SMALL: it says who the OWNER and the MANAGER
// of an account are and changes either, and it sends the person to the page
// that owns the rest. Keys, passkeys, recovery, members and approvals are
// the auth service's (its own control panel, shown in place); a package's
// versions and upgrades are the App Store's.

/** Who the page is for. */
export type Session = {
    /** False until it is known who is signed in. */
    ready: boolean;
    /** The signed-in account; "": nobody. */
    user: string;
    /** Something the person should know about what is shown (it may be behind); "": nothing. */
    notice: string;
};

/** An account or service that a package contains. */
export type Contained = { account: string; /** What it is in the package, in a few words: "The shop itself". */ words: string };

/** A package's listing in the App Store, whole. */
export type Listing = {
    /** The package's name, as the App Store lists it. */
    name: string;
    /** An address of its icon; "": none (the initial is shown). */
    icon: string;
    /** The account that publishes it. */
    publisher: string;
    /** The version that is installed: "1.4.2". */
    version: string;
    /** One or two sentences. */
    words: string;
    /** The accounts and services of the package, this account among them. */
    contains: Contained[];
    /** The address of its page in the App Store: versions, upgrades and publishing are there. */
    manage: string;
};

/**
 * Whether an account runs a service. `known: false`: this cannot be said
 * (the page then says nothing of it). `since`: seconds, where known.
 * `listing`: its package in the App Store; absent: the service is in no listing.
 */
export type ServiceState = { known: false } | { known: true; runs: false } | { known: true; runs: true; since?: number; listing?: Listing };

/**
 * One answer of a watch. `data`: what it selects, as it is now. `error`: it could not be said, in words for a
 * person (what was shown before stays). `pending`: it includes what the person did here and the network has not
 * yet said. `followed`: changes made elsewhere arrive by themselves; false: it is as of when the watch was opened
 * or the person last did something, and the page says "Not live".
 */
export type Live<T> = { pending: boolean; followed: boolean; data?: T; error?: string };
/** Stops a watch: nothing more is handed over. */
export type Stop = () => void;

/** Another app asks to update an account's service (the plugin's `Asking`). */
export type Asking = {
    id: string;
    app: string;
    account: string;
    codeHash: string;
    size: number;
    /** "Allow <app> to replace the program of <account>?": the plugin's words, shown as they are. */
    question: string;
    /** "Always trust <app> for this": the plugin's words. */
    always: string;
    /** Seconds. */
    askedAt: number;
};

/** An app that is always trusted for an account (the plugin's `TrustedApp`). */
export type TrustedApp = { account: string; app: string; since: number };

/** Another app asks to publish an account's pages, or to take them down (the plugin's `AskingPages`). */
export type AskingPages = {
    id: string;
    app: string;
    account: string;
    /** "Allow <app> to publish the pages of <account>?" or "Allow <app> to take down the pages of <account>?": the plugin's words, shown as they are. */
    question: string;
    /** What allowing it does, in one line under the question: the plugin's words. */
    note: string;
    /** "Always trust <app> to publish the pages of <account>": the plugin's words. "": no such choice is offered (taking pages down is asked every time). */
    always: string;
    /** The id of the folder that holds the pages, as the Files app shows a folder's id: the plugin's text, shown as it is. "": none (the pages are taken down). */
    folderId: string;
    /** Seconds. */
    askedAt: number;
};

/** An app that is always trusted to publish an account's pages (the plugin's `TrustedPages`). `kind` is the plugin's: what taking the trust back names. */
export type TrustedPages = { account: string; app: string; kind: number; since: number };

/** A request that waits, whichever of the plugin's two tables it is a row of. */
export type Waiting = { about: "program"; request: Asking } | { about: "pages"; request: AskingPages };

// ------------------------------------------------- the account itself
//
// WHAT CANNOT BE SAID IS LEFT OUT. Every part below that a set of hooks
// cannot answer is absent (`undefined`, or `null` for a whole tab), and the
// page then shows nothing of it: no empty control, no promise, no way out to
// another app. The dummy answers everything (the design); the live hooks
// answer what the accounts plugin can say today.

/**
 * Why the signed-in person may act as an account.
 * `self`: it is the account they are signed in as. `passkey`: another account their passkey signs in to.
 * `owner-manager` / `owner` / `manager`: they alone hold that slot.
 * `owner-team` / `manager-team`: they are one of several who hold it together. `none`: they may not.
 */
export type Access = "self" | "passkey" | "owner-manager" | "owner" | "manager" | "owner-team" | "manager-team" | "none";

/** An account that another owns or manages, and how. */
export type Related = { account: string; relation: Exclude<Access, "self" | "passkey" | "none"> };

export type About = { displayName: string; bio: string; /** An address of the picture; "": none (the initial is shown). */ picture: string; canEdit: boolean };

export type Profile = {
    account: string;
    about?: About;
    /** Seconds. */
    created?: number;
    /** The account that created this one, where it was not the account's own doing. */
    createdBy?: string;
    invitedBy?: string;
    /** A person's account, or one that runs a service (an app). */
    kind?: "person" | "service";
    access?: Access;
    /** The accounts this one owns or manages. */
    accounts?: Related[];
};

/** A person (an account), as a card: picture, name, account name. */
export type Person = { account: string; displayName: string; /** An address of the picture; "": none. */ picture: string; /** It is the signed-in account. */ you: boolean };

/**
 * The control panel of an auth service for one slot of one account: that service's own page, shown in place.
 * The address is never read from the chain or from this page's address: it is the service's own site at
 * the one well-known path, with the account as its parameter (ui/SPEC.md, `owner.panel.address`).
 */
export type Panel = { address: string; /** The origin of the service's site: the only one a height is taken from. */ origin: string };

/** An auth service, described for a person: for one account and, where it is a slot's holder, for that slot (its panel is that side's). */
export type AuthService = {
    /** Its account. Said only inside Details. */
    service: string;
    name: string;
    /** An address of its icon; "": none (the initial is shown). */
    icon: string;
    /** One sentence, for the list a person chooses from. */
    words: string;
    /** Who publishes it, from its App Store listing; "": it has no listing. */
    publisher: string;
    /** The network's producers stand behind it (they control its account). */
    backed: boolean;
    /** The address of its own page for the account asked about; "": it has none. */
    page: string;
    /** Its control panel for that account; absent: it has none, or the producers do not stand behind it. */
    panel?: Panel;
};

/** Who or what holds a slot: an individual account, or an auth service (with the one line it reports of this account). */
export type Holder = { kind: "account"; person: Person } | { kind: "service"; service: AuthService; /** "Passkey", "3 people, any 2"; "": it reports none. */ summary: string };

export type Slot = "owner" | "manager";
/** What a slot is to be given to. */
export type Choice = { kind: "account"; account: string } | { kind: "service"; service: string };

/** The owner and the manager of an account. */
export type Slots = {
    owner: Holder;
    /** Always its own holder, shown as the owner is: where it is what the owner is, it is that again, for the manager's side. */
    manager: Holder;
    /** Whether the signed-in person may change each. Only the owner changes the owner. */
    canChange: Record<Slot, boolean>;
    /** A change of a slot that waits for the others who own the account; absent: none. */
    waiting?: { slot: Slot; words: string }[];
};
/** What became of a change: done, or (false) it waits for the others who own the account. */
export type Outcome = { applied: boolean };

/** How an address names an account and a tab (`AccountsHooks.home.addressing`). */
export type Addressing = "path" | "fragment";

export interface AccountsHooks {
    session(): Session;
    /** Now, and at each change. Returns the stop. */
    onSession(handler: (session: Session) => void): () => void;
    /** The network's name: the first word of the page's path. */
    network(): Promise<string>;

    /** The time, in seconds. */
    now(): number;

    // ---- what the page shows: watched ----

    /** Who the account is. Parts that cannot be said are absent. */
    watchProfile(account: string, onItem: (item: Live<Profile>) => void): Stop;
    /** Its owner and its manager; null: nothing of them can be said (the page then has no such tab). */
    watchSlots(account: string, onItem: (item: Live<Slots | null>) => void): Stop;
    /** The service it runs, and its package in the App Store. */
    watchServices(account: string, onItem: (item: Live<ServiceState>) => void): Stop;
    /** The auth services the network offers, described for `account` (each one's page and panel are for it): watched while the person chooses. */
    watchAuthServices(account: string, onItem: (item: Live<AuthService[]>) => void): Stop;
    /** The account of that name as a person's card; null: there is none. Watched while the person is asked to confirm it. */
    watchPerson(name: string, onItem: (item: Live<Person | null>) => void): Stop;
    /** The requests of other apps that wait for the signed-in person's decision, oldest first. */
    watchRequests(onItem: (item: Live<Asking[]>) => void): Stop;
    /** The apps the signed-in person always trusts. */
    watchTrusted(onItem: (item: Live<TrustedApp[]>) => void): Stop;
    /** The requests of other apps about an account's pages (to publish them, to take them down) that wait for the signed-in person's decision, oldest first. */
    watchPageRequests(onItem: (item: Live<AskingPages[]>) => void): Stop;
    /** The apps the signed-in person always trusts to publish an account's pages: a trust of its own, not the one of `watchTrusted`. */
    watchTrustedPages(onItem: (item: Live<TrustedPages[]>) => void): Stop;
    /**
     * ONE request that waits for the signed-in person's decision, by its id, whichever it is about (the approval
     * page, approve.html: the id is in its address); null: none waits under that id (it was answered, it waited
     * too long, or it is no request's id). Nothing of any other request is handed over.
     */
    watchRequest(id: string, onItem: (item: Live<Waiting | null>) => void): Stop;

    // ---- what the person does: intents ----

    saveAbout(account: string, about: { displayName: string; bio: string }): Promise<void>;
    /** `to` becomes the owner or the manager of `account`. */
    changeSlot(account: string, slot: Slot, to: Choice): Promise<Outcome>;
    /** The decision about a request, whichever it is about. */
    answerRequest(id: string, allow: boolean, always: boolean): Promise<void>;
    distrust(account: string, app: string): Promise<void>;
    /** Takes a trust to publish back: `kind` is what its row says (`TrustedPages.kind`). */
    distrustEntry(account: string, app: string, kind: number): Promise<void>;

    /** Another app's request is to be shown now (its id). Returns the stop. */
    onPresent(handler: (request: string) => void): () => void;

    /**
     * THE PAGE AND HOME. An app is used in Home, never at its own address: Home shows this page in its frame, says
     * who is signed in, and is the one that signs anybody in.
     */
    home: {
        /**
         * How the page's address names the account and the tab: by its path (`/<account>/<tab>`, which is
         * `/@accounts/<account>/<tab>` of Home's address), or by what follows `#` (the mock: one file, opened from disk).
         */
        addressing: Addressing;
        /** The page is at its own address on a network and the tab is on its way to Home: nothing is drawn or asked. */
        leaving(): boolean;
        /** The page is shown inside Home. It then has NO SIGN-IN OF ITS OWN: Home is asked (`askSignIn`). */
        inside(): boolean;
        /** Home is asked to sign somebody in. */
        askSignIn(): void;
        /** Home names another place of this page (Back, a link from another app): its path. Returns the stop. */
        onPlace(handler: (path: string) => void): () => void;
    };

    links: {
        /** The sign-in page, for a page that is not inside Home (`home.inside`). */
        signIn(): string;
        /** Where an account's service is listed in the App Store; "": that cannot be offered here. */
        listInStore(account: string): string;
    };

    /**
     * THE APPROVAL PAGE ON A PAGE OF ITS OWN (approve.html at the top of a tab: where an app at its own address
     * sent the person to answer). It is the one page of Accounts that stays at its own address, and only there
     * does it draw a way on: in a frame (Home's window) it draws none, and Home takes the window away.
     */
    own: {
        /** The page is the top of its tab. */
        tab(): boolean;
        /** The person pressed "Sign in": to the sign-in page, and back to this same address. */
        signIn(): void;
        /** The person pressed "Choose the account": to the sign-in page's accounts, and back to this same address. */
        chooseAccount(): void;
        /** The address of an app's own site, by the app's account: where "Back to @app" leads. */
        siteOf(app: string): string;
    };
}

/** What a failed hook says, for a person. */
export const why = (e: unknown): string => (e as Error)?.message || String(e);
