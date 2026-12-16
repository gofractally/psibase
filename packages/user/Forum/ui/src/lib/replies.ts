// WHO ANSWERS WHOM IN A TOPIC, from the posts the page has: the mark on a reply, the count under a post, and the
// few words of a post that a list of replies shows.
//
// THE CHAIN KEEPS NO COUNT OF A POST'S REPLIES (a reply names the post it answers; nothing is written to that
// post). So the count is of the posts THE PAGE HAS LOADED, and where later posts of the topic are not loaded yet it
// is said as "at least" (`repliesLabel`, `more`).

/** As much of a post as this file reads. */
export type Answering = { number: number; reply_to: number };

/**
 * THE MARK ON A REPLY: the number of the post it answers, for EVERY reply to a post, the one right above it too (a
 * reader who lands on a post by its link does not know what stood above it). Nothing for a reply to the topic
 * itself (`reply_to` 0), for the first post, and for a number that cannot be an earlier post.
 */
export const answers = (post: Answering): number | undefined =>
    Number.isInteger(post.reply_to) && post.reply_to >= 1 && post.reply_to < post.number ? post.reply_to : undefined;

/** For each post that is answered among `posts`: the numbers of the posts that answer it, in order. */
export const repliesIn = (posts: readonly Answering[]): Map<number, number[]> => {
    const by = new Map<number, number[]>();
    for (const post of posts) {
        const to = answers(post);
        if (to === undefined) continue;
        const list = by.get(to);
        if (list) list.push(post.number);
        else by.set(to, [post.number]);
    }
    for (const list of by.values()) list.sort((a, b) => a - b);
    return by;
};

/**
 * What the count under a post says: "1 reply", "3 replies"; `more` (later posts of the topic are not loaded):
 * "3+ replies", since some of those may answer it too. Nothing for none.
 */
export const repliesLabel = (n: number, more: boolean): string => {
    if (!(n > 0)) return "";
    if (more) return `${n}+ replies`;
    return n === 1 ? "1 reply" : `${n} replies`;
};

/** The most of a post's text that a list of replies shows. */
export const EXCERPT = 160;

/**
 * A post's text as one line of plain words for a list: the marks of Markdown that are not words (emphasis, code
 * ticks, heading and quote and list marks, a link's address) are left out, white space is one space, and it is cut
 * at `EXCERPT` characters on a word where there is one.
 */
export const excerpt = (text: string, most = EXCERPT): string => {
    const plain = text
        .replace(/```[^\n]*\n?/g, " ")
        .replace(/\[([^\]\n]+)\]\([^()\s]+\)/g, "$1")
        .replace(/^\s{0,3}(?:#{1,6}\s+|>\s?|[-*+]\s+|\d+[.)]\s+)/gm, "")
        .replace(/(\*\*|\*|`)/g, "")
        .replace(/\s+/g, " ")
        .trim();
    if (plain.length <= most) return plain;
    const cut = plain.slice(0, most);
    const space = cut.lastIndexOf(" ");
    return `${(space > most * 0.6 ? cut.slice(0, space) : cut).trimEnd()}…`;
};
