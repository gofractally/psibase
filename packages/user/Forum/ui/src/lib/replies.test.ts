import { describe, expect, it } from "vitest";

import { postLink, postPath } from "./handed-link";
import { EXCERPT, answers, excerpt, repliesIn, repliesLabel } from "./replies";

const forum = { protocol: "https:", host: "forum.net.example:8443" };

describe("the mark on a reply", () => {
    it("EVERY reply to a post has it, THE ONE RIGHT ABOVE IT TOO", () => {
        expect(answers({ number: 3, reply_to: 2 })).toBe(2);
        expect(answers({ number: 7, reply_to: 2 })).toBe(2);
        expect(answers({ number: 2, reply_to: 1 })).toBe(1);
    });
    it("a reply to the topic itself has none, nor has the first post, nor a number that is not an earlier post", () => {
        expect(answers({ number: 3, reply_to: 0 })).toBeUndefined();
        expect(answers({ number: 1, reply_to: 0 })).toBeUndefined();
        expect(answers({ number: 3, reply_to: 3 })).toBeUndefined();
        expect(answers({ number: 3, reply_to: 9 })).toBeUndefined();
        expect(answers({ number: 3, reply_to: -1 })).toBeUndefined();
        expect(answers({ number: 3, reply_to: 1.5 })).toBeUndefined();
    });
});

describe("the count under a post", () => {
    const posts = [
        { number: 1, reply_to: 0 },
        { number: 2, reply_to: 1 },
        { number: 3, reply_to: 2 },
        { number: 4, reply_to: 0 },
        { number: 6, reply_to: 2 },
        { number: 5, reply_to: 2 },
        { number: 7, reply_to: 1 },
    ];
    it("is of the posts that answer THAT post, in order; a reply to the topic counts for no post", () => {
        const by = repliesIn(posts);
        expect(by.get(1)).toEqual([2, 7]);
        expect(by.get(2)).toEqual([3, 5, 6]);
        expect(by.has(3)).toBe(false);
        expect(by.has(4)).toBe(false);
        expect(by.has(0)).toBe(false);
        expect([...by.keys()].sort()).toEqual([1, 2]);
    });
    it("says one reply, or how many; nothing for none", () => {
        expect(repliesLabel(0, false)).toBe("");
        expect(repliesLabel(0, true)).toBe("");
        expect(repliesLabel(1, false)).toBe("1 reply");
        expect(repliesLabel(3, false)).toBe("3 replies");
    });
    it("WHERE LATER POSTS ARE NOT LOADED it says at least that many", () => {
        expect(repliesLabel(1, true)).toBe("1+ replies");
        expect(repliesLabel(3, true)).toBe("3+ replies");
    });
});

describe("the first words of a post, for a list of replies", () => {
    it("are plain words: no marks of Markdown, no address of a link, one line", () => {
        expect(excerpt("# Title\n\n> quoted **bold** and *soft* `code`\n- an item\n1. first\n[the docs](https://docs.example/a?b=c) end")).toBe(
            "Title quoted bold and soft code an item first the docs end",
        );
        expect(excerpt("```rust\nlet a = 1;\n```")).toBe("let a = 1;");
    });
    it("are cut on a word, with the mark that there is more", () => {
        const long = Array.from({ length: 60 }, (_, i) => `word${i}`).join(" ");
        const cut = excerpt(long);
        expect(cut.length).toBeLessThanOrEqual(EXCERPT + 1);
        expect(cut.endsWith("…")).toBe(true);
        expect(long.startsWith(cut.slice(0, -1))).toBe(true);
        expect(long[cut.length - 1]).toBe(" ");
        expect(excerpt("short")).toBe("short");
        expect(excerpt("x".repeat(400))).toBe(`${"x".repeat(EXCERPT)}…`);
    });
});

describe("a post's permalink", () => {
    it("IS THE POST'S ADDRESS IN HOME, never of Forum's own host", () => {
        expect(postLink("/c/cats", 12, 3, forum)).toBe("https://home.net.example:8443/@forum/c/cats/t/12/3");
        expect(new URL(postLink("/c/cats", 12, 3, forum)).host).toBe("home.net.example:8443");
    });
    it("names the topic and the post; inside Forum the same post is the router's path", () => {
        expect(postPath("/c/cats", 12, 3)).toBe("/c/cats/t/12/3");
        expect(postLink("/c/dogs", 4, 40, forum).endsWith("/@forum/c/dogs/t/4/40")).toBe(true);
    });
});
