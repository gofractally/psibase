// EVERYTHING THE HOSTS PAGE ASKS OF THE WORLD OUTSIDE IT (packages/user/UI-LOOP.md). The page imports `data` from
// "@/data" and nothing else that leaves the page. `dummy.ts` answers with made-up hosts; `live.ts` is the network.
// A method that `live.ts` cannot answer yet is a request to the back end: its signature here is what is asked for.

/** What a host says it offers. `relay`: it connects two devices that cannot reach each other directly. */
export type Offer = "files" | "mailbox" | "relay";

export type Host = {
    account: string;
    /** The listing's name; "": the account has no listing yet. */
    name: string;
    domain: string;
    /** Its domain is under the network's own: an app contacts it without asking Home. */
    inNetwork: boolean;
    /** The chain's claim, the node's own word and a signed challenge all agree. */
    verified: boolean;
    /** The account's profile picture; null: none (a letter is drawn). */
    picture: string | null;
    pitch: string;
    /** Two-letter countries, as the host itself says. */
    countries: string[];
    /** PSI for one GB kept for one month. */
    storagePrice: string;
    /** PSI for one GB sent, received or relayed: what a relay carries is counted as transfer (there is no price of its own). */
    transferPrice: string;
    /** What the host lets an account run up before paying, in PSI: its own risk (its `credit_limit` on chain). Not a monthly allowance. */
    grace: string;
    offers: Offer[];
    /** Average of the reviews, 0 to 5; 0 with `reviews` 0. */
    stars: number;
    reviews: number;
    /** How many reviews gave 5, 4, 3, 2, 1 stars. */
    starCounts: [number, number, number, number, number];
    /** Accounts whose first host this is. */
    firstChoiceOf: number;
    /** Accounts that list it at all. */
    listedBy: number;
    producer: boolean;
    points: string[];
    about: string;
    /** The key its nodes sign with, as text. */
    key: string;
};

export type Review = { account: string; name: string; stars: number; when: string; text: string };

export type Sort = "first-choice" | "listed" | "rating" | "price" | "speed";

/** A person's hosts: the public list, in the order they prefer them (at most `MAX_HOSTS`), and those kept on this device only. */
export type MyHosts = { list: string[]; thisDeviceOnly: string[] };
export const MAX_HOSTS = 5;

/** One measurement from this device. `ms` null: the host did not answer. */
export type Ping = { account: string; ms: number | null; at: number };

export type Totals = { hosts: number; producers: number; producersThatHost: number };

export interface Data {
    /** The registry. `country` "": any. */
    hosts(query: { sort: Sort; country: string }): Promise<Host[]>;
    host(account: string): Promise<Host | null>;
    reviews(account: string): Promise<Review[]>;
    totals(): Promise<Totals>;
    /** The signed-in account's hosts. */
    myHosts(): Promise<MyHosts>;
    /** Replaces the public list, in this order: one transaction. */
    setMyHosts(list: string[]): Promise<void>;
    /** Keeps a host on this device only, or stops keeping it. Nobody is told. */
    setThisDeviceOnly(account: string, kept: boolean): Promise<void>;
    /**
     * Measures the answer time of one host from this device (its `/ping`). Only ever called on a press: the host
     * sees the person's internet address.
     */
    ping(account: string): Promise<Ping>;
    /** The last measurements kept on this device. */
    pings(): Promise<Ping[]>;
    /** Whether the person has allowed `app` to contact this outside host (Home's record). */
    allowed(domain: string): Promise<boolean>;
    /** Home asks the person; the page cannot answer for them. */
    askHomeToAllow(domain: string): Promise<boolean>;
    /** One review for each host from each account; sending again replaces it. */
    postReview(account: string, stars: number, text: string): Promise<void>;
}
