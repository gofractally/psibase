// A PAGE OF POSTS WITH EACH POST'S TEXT DRAWN: the plugin's `posts`, then ONE `render` for the page's texts. A post
// reaches the screen with its text already drawn, so nothing is shown first as it was typed and nothing moves when
// the drawing arrives.
import type { Connection, ForumPlugin, Post } from "@/plugin";

/** A post, and its text as the plugin drew it (HTML the plugin cleaned; "" for a post with no text to show). */
export type Drawn = Post & { html: string };

/**
 * Draws the texts of a page of a topic's posts. `topicLink`: the address in Home of the topic's posts (handed-link.ts
 * `postsLink`). `known`: who wrote each post of the topic the page has had so far; this page's are added to it. A
 * quote is headed by the author the page knows for the post it links, so it is the plugin that is told, each time.
 */
export const drawing =
    (plugin: Pick<ForumPlugin, "call">, topicLink: string, known: Map<number, string>) =>
    async (page: Connection<Post>): Promise<Connection<Drawn>> => {
        for (const { node } of page.edges) if (node.author.account) known.set(node.number, node.author.account);
        const shown = page.edges.map((edge) => edge.node).filter((post) => post.text);
        const drawn = shown.length
            ? await plugin.call("render", {
                  texts: shown.map((post) => ({ text: post.text, mentions: post.mentions.map((m) => m.account) })),
                  topic_link: topicLink,
                  authors: [...known].map(([number, author]) => ({ number, author })),
              })
            : [];
        if (drawn.length !== shown.length) throw new Error("The posts could not be drawn.");
        const html = new Map(shown.map((post, i) => [post.number, drawn[i]]));
        return { ...page, edges: page.edges.map((edge) => ({ ...edge, node: { ...edge.node, html: html.get(edge.node.number) ?? "" } })) };
    };
