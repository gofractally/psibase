// The client plugin, played at its API (../lib/plugin.ts): a store in
// memory that answers the page's LIVE QUERIES as the plugin does and does
// its commands. It records every call (`calls`: the page's intents; there
// is no read among the plugin's calls) and every live query opened
// (`opened`), so that a test can say what the page asked. What changes
// while a page is open (an app added elsewhere, a review, a listing) is
// TOLD to the open queries (`tell`), each of which is answered again if its
// answer differs: as the plugin does when its service's event comes.
import type { ClientPluginState } from "@psibase/common-lib";

import type { AppPage, Card, LiveItem, Methods, Review, StorePlugin } from "@/lib/plugin";

import { type FakeRequest, bytesOf, requestOf } from "./fake-queries";

export type Call = { method: keyof Methods; args: Record<string, unknown> };

/** A live query the page opened. */
export type Opened = FakeRequest & {
    stopped: boolean;
    onItem: (item: LiveItem) => void;
    onEnd?: (error?: string) => void;
    /** The answer sent last, as JSON: one that does not differ is not sent again. */
    last: string | null;
};

export type QueryName = "categories" | "featured" | "apps" | "app" | "reviews";

/** A record with its members named in camel case, as an answer names them. */
const camel = (value: unknown): unknown => {
    if (Array.isArray(value)) return value.map(camel);
    if (value === null || typeof value !== "object") return value;
    return Object.fromEntries(Object.entries(value).map(([key, member]) => [key.replace(/_([a-z])/g, (_, letter: string) => letter.toUpperCase()), camel(member)]));
};

export const card = (account: string, name: string, over: Partial<Card> = {}): Card => ({
    account,
    name,
    line: `About ${name}`,
    category: "tools",
    icon: `/listing/${account}/icon?v=1`,
    banner: "",
    control: "",
    added: 0,
    pre_added: false,
    published: 1796860800,
    updated: 1796947200,
    reviews: 0,
    average: "",
    ...over,
});

export class FakePlugin implements StorePlugin {
    calls: Call[] = [];
    /** Every live query the page opened, in order. */
    opened: Opened[] = [];
    /** The listed apps, in the order of their names. */
    cards: Card[] = [];
    featured: string[] = [];
    /** The apps the signed-in account has. */
    mine = new Set<string>();
    /** By app: its reviews, newest first. */
    reviews = new Map<string, Review[]>();
    /** The plugin could not be started, and why: a live query ends with these words, and the state stays `starting`. */
    unreachable?: string;
    private wasUnreachable = false;
    /** A query that fails, and its words. */
    failing: Partial<Record<QueryName, string>> = {};
    /** For a test: what a query's answer names as its account, in place of who is signed in. */
    answersAs?: string;
    /** For a test: a query opened while this is set is answered only at `tell()`. */
    hold = false;
    /** A command the store refuses, in its words. */
    refuses?: string;
    private stateHandlers: ((state: ClientPluginState) => void)[] = [];

    constructor(public user = "alice") {}

    // ---- what a test puts there ----

    lists(...cards: Card[]) {
        this.cards.push(...cards);
        this.cards.sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
        return this;
    }
    asked(name: QueryName) {
        return this.opened.filter((query) => query.name === name);
    }
    /** The open queries are answered again (each only if its answer differs). */
    tell() {
        for (const query of this.opened) this.answer(query);
    }
    /** The signed-in account adds `app` somewhere else: another device, the dock. The service says so. */
    addedElsewhere(app: string) {
        this.change(app, true);
        this.tell();
    }
    /** Somebody reviewed `app` (the service says it to the reviewer and to the app). */
    reviewed(app: string, review: Review) {
        const list = (this.reviews.get(app) ?? []).filter((r) => r.account !== review.account);
        this.reviews.set(app, [review, ...list]);
        this.rate(app);
        this.tell();
    }

    private change(app: string, on: boolean) {
        const card = this.cards.find((c) => c.account === app);
        if (on === this.mine.has(app)) return;
        if (on) this.mine.add(app);
        else this.mine.delete(app);
        if (card && !card.pre_added) card.added = Number(card.added) + (on ? 1 : -1);
    }
    private rate(app: string) {
        const card = this.cards.find((c) => c.account === app);
        const list = this.reviews.get(app) ?? [];
        if (!card) return;
        card.reviews = list.length;
        card.average = list.length ? (list.reduce((sum, r) => sum + r.stars, 0) / list.length).toFixed(1) : "";
    }

    // ---- the plugin ----

    state(): ClientPluginState {
        if (this.unreachable !== undefined) return { status: "starting", user: "", service: "appstore", session: 0 } as unknown as ClientPluginState;
        return { status: "live", user: this.user, service: "appstore", session: 1 } as unknown as ClientPluginState;
    }
    onState(handler: (state: ClientPluginState) => void) {
        this.stateHandlers.push(handler);
        handler(this.state());
        return () => {};
    }
    onSession() {
        return () => {};
    }
    live(query: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void): () => void {
        const one: Opened = { ...requestOf(query), stopped: false, onItem, onEnd, last: null };
        this.opened.push(one);
        // (Never within the call that opens it: the first answer comes after.)
        void Promise.resolve().then(() => {
            if (one.stopped) return;
            if (this.unreachable !== undefined) {
                this.wasUnreachable = true;
                one.stopped = true;
                return onEnd?.(this.unreachable);
            }
            // (The plugin is there now, where it was not: whoever waited for its state is told.)
            if (this.wasUnreachable) {
                this.wasUnreachable = false;
                for (const handler of this.stateHandlers) handler(this.state());
            }
            if (!this.hold) this.answer(one);
        });
        return () => {
            one.stopped = true;
        };
    }

    /** What the plugin says of an app's place in a person's files, where a test says another thing than the default. */
    storage: Record<string, { says: string; fits: boolean }> = {};

    private page(account: string): AppPage | null {
        const card = this.cards.find((c) => c.account === account);
        if (!card) return null;
        const list = this.reviews.get(account) ?? [];
        return {
            card,
            developer_name: `${card.name} Makers`,
            control_says: "One key controls this app's account, as with most accounts.",
            about: `# ${card.name}\n\nIt does what it says.`,
            shots: [],
            works_with: [],
            source: "",
            terms: "",
            mine: this.mine.has(account),
            rating: { reviews: list.length, average: String(card.average), bars: [5, 4, 3, 2, 1].map((stars) => list.filter((r) => r.stars === stars).length) },
            my_review: list.find((r) => r.account === this.user) ?? null,
            storage_says: this.storage[account]?.says ?? `${card.name} may keep up to 256 KB in your files. You are asked before it is added.`,
            fits: this.storage[account]?.fits ?? true,
        };
    }

    /** One answer of an open query, sent if it differs from the last. */
    private answer(query: Opened) {
        if (query.stopped) return;
        const name = query.name as QueryName;
        const v = query.variables as { first: number; category: string; search: string; account: string; app: string };
        let said: { data: Record<string, unknown>; errors?: { message: string }[] };
        if (this.failing[name]) {
            said = { data: { ...(name === "app" ? { user: this.user } : {}), [name]: null }, errors: [{ message: this.failing[name]! }] };
        } else {
            switch (name) {
                case "categories":
                    said = { data: { categories: ["games", "productivity", "money", "social", "tools", "media", "developer", "network"] } };
                    break;
                case "featured":
                    said = { data: { featured: this.featured.map((account) => this.cards.find((c) => c.account === account)).filter(Boolean) } };
                    break;
                case "apps": {
                    const all = this.cards.filter((c) => (!v.category || c.category === v.category) && c.name.toLowerCase().startsWith(v.search.toLowerCase()));
                    said = { data: { apps: { edges: all.slice(0, v.first).map((node) => ({ node, cursor: node.account })), hasNextPage: all.length > v.first } } };
                    break;
                }
                case "app":
                    said = { data: { user: this.answersAs ?? this.user, app: this.page(v.account) } };
                    break;
                case "reviews": {
                    const all = this.reviews.get(v.app) ?? [];
                    said = { data: { reviews: { reviews: all.slice(0, v.first), hasNextPage: all.length > v.first } } };
                    break;
                }
            }
        }
        const text = JSON.stringify(camel(said));
        if (text === query.last) return;
        query.last = text;
        query.onItem({ block: 41, pending: false, followed: !!this.user, answer: bytesOf(camel(said)) });
    }

    async call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]> {
        this.calls.push({ method, args: args as Record<string, unknown> });
        if (this.refuses) throw new Error(this.refuses);
        const { account } = args as { account: string };
        switch (method) {
            case "add":
            case "remove":
                this.change(account, method === "add");
                // (The service's event says it; the plugin answers the open queries again.)
                this.tell();
                return (
                    method === "add"
                        ? `Added to your dock. ${this.cards.find((c) => c.account === account)?.name ?? account} may keep up to 256 KB in your files.`
                        : "Removed from your dock. Its files stay in your files until you delete them in Files."
                ) as Methods[K]["result"];
            case "review": {
                const { stars, text } = args as Methods["review"]["args"];
                this.reviewed(account, { account: this.user, name: "", stars, time: 1796947200, text });
                return "Your review is posted" as Methods[K]["result"];
            }
            default: {
                this.reviews.set(account, (this.reviews.get(account) ?? []).filter((r) => r.account !== this.user));
                this.rate(account);
                this.tell();
                return "Your review is removed" as Methods[K]["result"];
            }
        }
    }
}
