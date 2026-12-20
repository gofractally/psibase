// The page's live queries against WHAT THE PLUGIN SAYS: the request bytes
// the page's prepared queries make are the very bytes the plugin's own
// tests make for the same text, and the answers read here are bytes the
// plugin wrote in those tests (src/fixtures, kept by
// ../../client-plugin/tests/page_queries.rs). Nothing is text on the way:
// the REAL prepared queries are used here (by their files: the page's other
// tests play the queries, vitest.config.mts), and the plugin is a stub that
// hands on the fixture's bytes.
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { appQuery } from "../generated/app.pql";
import { appsQuery } from "../generated/apps.pql";
import { categoriesQuery } from "../generated/categories.pql";
import { featuredQuery } from "../generated/featured.pql";
import { reviewsQuery } from "../generated/reviews.pql";
import { watchLive, written } from "./live";
import type { AppPage, Card, LiveItem, Review, StorePlugin } from "./plugin";

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "../fixtures", `${name}.bin`)));
const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");

/** A plugin that records the live queries opened and lets the test hand them items. */
const stub = () => {
    const opened: { query: Uint8Array; onItem: (item: LiveItem) => void }[] = [];
    const plugin = {
        call: async () => "",
        live: (query: Uint8Array, onItem: (item: LiveItem) => void) => {
            opened.push({ query, onItem });
            return () => undefined;
        },
        state: () => ({ status: "live", reason: "", user: "alice", service: "appstore", session: 1 }),
        onState: () => () => undefined,
        onSession: () => () => undefined,
    } as unknown as StorePlugin;
    return { plugin, opened };
};
const item = (name: string, block = 41): LiveItem => ({ block, pending: false, followed: true, answer: fixture(name) });

describe("the page's prepared queries and the plugin's own bytes", () => {
    // THE FAULT THIS CATCHES: a query file that is no longer what the plugin's tests prepared (a field renamed on
    // one side, a variable in another order).
    it("makes the request bytes the plugin's tests make for the same query", () => {
        expect(hex(categoriesQuery.request({}))).toBe(hex(fixture("categories.request")));
        expect(hex(featuredQuery.request({}))).toBe(hex(fixture("featured.request")));
        expect(hex(appsQuery.request({ first: 24, category: "", search: "" }))).toBe(hex(fixture("apps.request")));
        expect(hex(appQuery.request({ account: "todo" }))).toBe(hex(fixture("app.request")));
        expect(hex(reviewsQuery.request({ app: "todo", first: 20 }))).toBe(hex(fixture("reviews.request")));
    });

    // THE FAULT THIS CATCHES: an answer read as another record than the plugin packed (the page would draw another
    // field's words), a 64-bit count that the components cannot draw, or a later answer not replacing the one shown.
    it("reads the plugin's answers as the records the page draws, and the next answer replaces the one before", () => {
        const { plugin, opened } = stub();
        let told = 0;
        const app = watchLive(plugin, "app", appQuery, { account: "todo" }, "alice", () => void told++);
        expect(app.read().data).toBeUndefined();
        opened[0].onItem(item("app.answer"));
        const first = written(app.read().data?.app) as AppPage;
        expect(first).toMatchObject({ developer_name: "Makers", mine: false, about: "It keeps a list.", shots: ["/listing/todo/shot/1?v=v1"], my_review: null });
        expect(first.card).toMatchObject({ account: "todo", name: "To do", icon: "/listing/todo/icon?v=v1", banner: "", added: 2, pre_added: false, reviews: 0, average: "" });
        expect(first.rating).toEqual({ reviews: 0, average: "", bars: [0, 0, 0, 0, 0] });
        expect(first.control_says).toContain("One key controls");
        expect(app.read().data?.user).toBe("alice");
        expect([app.read().block, app.read().followed, app.read().error]).toEqual([41, true, undefined]);
        // After the account added it somewhere: the plugin's next answer, with nothing asked.
        opened[0].onItem(item("app.added.answer", 42));
        const after = written(app.read().data?.app) as AppPage;
        expect([after.mine, after.card.added]).toEqual([true, 3]);
        expect(app.read().block).toBe(42);
        expect(told).toBe(2);
        expect(opened.length).toBe(1);
        app.stop();

        const apps = watchLive(plugin, "apps", appsQuery, { first: 24, category: "", search: "" }, null, () => undefined);
        opened[1].onItem(item("apps.answer"));
        const cards = written(apps.read().data?.apps?.edges.map((edge) => edge.node)) as Card[];
        expect(cards.map((card) => [card.account, card.pre_added])).toEqual([["todo", false], ["tokens", true]]);
        expect(apps.read().data?.apps?.hasNextPage).toBe(false);
        apps.stop();

        const featured = watchLive(plugin, "featured", featuredQuery, {}, null, () => undefined);
        opened[2].onItem(item("featured.answer"));
        expect((written(featured.read().data?.featured) as Card[])[0].name).toBe("To do");
        featured.stop();

        const categories = watchLive(plugin, "categories", categoriesQuery, {}, null, () => undefined);
        opened[3].onItem(item("categories.answer"));
        expect(categories.read().data?.categories).toEqual(["games", "productivity", "money", "social", "tools", "media", "developer", "network"]);
        categories.stop();

        const reviews = watchLive(plugin, "reviews", reviewsQuery, { app: "todo", first: 20 }, null, () => undefined);
        opened[4].onItem(item("reviews.answer"));
        expect(written(reviews.read().data?.reviews?.reviews) as Review[]).toEqual([{ account: "bob", name: "", stars: 5, time: 1796947200, text: "Good\nTwo lines" }]);
        reviews.stop();
    });

    // THE FAULTS THIS CATCHES: an app that is not in the store read as "could not be read" (or the other way
    // round); a failed field shown as an empty page with no reason.
    it("tells an app that is not in the store from one that could not be read", () => {
        const { plugin, opened } = stub();
        const none = watchLive(plugin, "app", appQuery, { account: "nosuch" }, "alice", () => undefined);
        opened[0].onItem(item("app.none.answer"));
        expect([none.read().data?.app, none.read().error]).toEqual([null, undefined]);
        none.stop();
        const failed = watchLive(plugin, "app", appQuery, { account: "chat" }, "alice", () => undefined);
        opened[1].onItem(item("app.failed.answer"));
        expect(failed.read().data?.app).toBeNull();
        expect(failed.read().error).toContain("the node is not answering");
        failed.stop();
    });
});
