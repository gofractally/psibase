import { describe, expect, it } from "vitest";

import type { Connection, Methods, Post } from "@/plugin";

import { drawing } from "./rendered";

const post = (number: number, account: string, text: string, mentions: string[] = []): Post => ({
    number,
    author: { no: number, account },
    time: 0,
    reply_to: 0,
    edited: 0,
    deleted: false,
    hidden: false,
    text,
    unreadable: false,
    mentions: mentions.map((m, i) => ({ no: 100 + i, account: m })),
    likes: 0,
    liked: false,
    text_len: text.length,
    stored_len: text.length,
});
const page = (...posts: Post[]): Connection<Post> => ({ edges: posts.map((node) => ({ node, cursor: `c${node.number}` })), pageInfo: { hasNextPage: false, hasPreviousPage: false, startCursor: "", endCursor: "" }, block: 7 });
const LINK = "https://home.net.example/@forum/c/cats/t/12/";

/** A plugin that draws a text as `<text>` and keeps what it was asked. */
const plugin = () => {
    const asked: Methods["render"]["args"][] = [];
    return {
        asked,
        call: (async (method: string, args: Methods["render"]["args"]) => {
            if (method !== "render") throw new Error(`asked for ${method}`);
            asked.push(args);
            return args.texts.map((t) => `<${t.text}>`);
        }) as never,
    };
};

describe("a page of posts, each with its text drawn", () => {
    it("gives every post the plugin's drawing of ITS OWN text, in one call", async () => {
        const p = plugin();
        const out = await drawing(p, LINK, new Map())(page(post(1, "alice", "one"), post(2, "bob", ""), post(3, "carol", "three", ["alice"])));
        expect(out.edges.map((e) => [e.node.number, e.node.html])).toEqual([[1, "<one>"], [2, ""], [3, "<three>"]]);
        expect(out.edges.map((e) => e.cursor)).toEqual(["c1", "c2", "c3"]);
        expect(out.block).toBe(7);
        expect(p.asked.length).toBe(1);
        // A post with no text to show (deleted, hidden) is not sent; the mentions are the post's own.
        expect(p.asked[0].texts).toEqual([{ text: "one", mentions: [] }, { text: "three", mentions: ["alice"] }]);
        expect(p.asked[0].topic_link).toBe(LINK);
    });
    it("tells the plugin who wrote each post the page has had, this page's and the earlier ones'", async () => {
        const p = plugin();
        const known = new Map<number, string>();
        const draw = drawing(p, LINK, known);
        await draw(page(post(1, "alice", "one"), post(2, "bob", "")));
        await draw(page(post(21, "carol", "later")));
        expect(p.asked[1].authors).toEqual([{ number: 1, author: "alice" }, { number: 2, author: "bob" }, { number: 21, author: "carol" }]);
    });
    it("asks nothing for a page with no text, and fails rather than show a text against another post", async () => {
        const p = plugin();
        const out = await drawing(p, LINK, new Map())(page(post(1, "alice", "")));
        expect(out.edges[0].node.html).toBe("");
        expect(p.asked.length).toBe(0);
        const short = { call: (async () => ["<only one>"]) as never };
        await expect(drawing(short, LINK, new Map())(page(post(1, "alice", "one"), post(2, "bob", "two")))).rejects.toThrow("could not be drawn");
    });
});
