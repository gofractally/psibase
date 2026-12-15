import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { Answered, PostNumber, RepliesCount, RepliesList, ReplyMark, type Shown } from "./replies";

const forum = { protocol: "https:", host: "forum.net.example:8443" };
const post = (number: number, account: string, text: string, more: Partial<Shown> = {}): Shown => ({ number, author: { account }, text, deleted: false, hidden: false, unreadable: false, ...more });
const draw = (node: React.ReactElement) => renderToStaticMarkup(node);
const words = (markup: string) => markup.replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim();

describe("a post's number", () => {
    const markup = draw(<PostNumber base="/c/cats" topic={12} number={3} go={() => undefined} at={forum} />);
    it("says #3 and LINKS TO THE POST'S ADDRESS IN HOME", () => {
        expect(words(markup)).toBe("#3");
        expect(markup).toContain('href="https://home.net.example:8443/@forum/c/cats/t/12/3"');
        expect(markup).not.toContain("//forum.");
    });
});

describe("the mark on a reply", () => {
    it("names whom it answers, as an account, and says whether the answered post is shown", () => {
        const closed = draw(<ReplyMark to={2} author="alice" open={false} onToggle={() => undefined} />);
        expect(words(closed)).toBe("@alice");
        expect(closed).toContain('data-account="alice"');
        expect(closed).toContain('aria-expanded="false"');
        expect(closed).toContain('aria-label="In reply to alice, post 2"');
        expect(draw(<ReplyMark to={2} author="alice" open onToggle={() => undefined} />)).toContain('aria-expanded="true"');
    });
    it("where the answered post is not known yet it names the post by its number", () => {
        const markup = draw(<ReplyMark to={41} open={false} onToggle={() => undefined} />);
        expect(words(markup)).toBe("#41");
        expect(markup).toContain('aria-label="In reply to post 41"');
    });
});

describe("the count under a post", () => {
    it("is not drawn for a post nobody answered", () => {
        expect(draw(<RepliesCount n={0} more={false} open={false} onToggle={() => undefined} />)).toBe("");
        expect(draw(<RepliesCount n={0} more open={false} onToggle={() => undefined} />)).toBe("");
    });
    it("says how many, and whether they are shown", () => {
        const markup = draw(<RepliesCount n={2} more={false} open={false} onToggle={() => undefined} />);
        expect(words(markup)).toBe("2 replies");
        expect(markup).toContain('aria-expanded="false"');
        expect(words(draw(<RepliesCount n={2} more open onToggle={() => undefined} />))).toBe("2+ replies");
    });
});

describe("the replies to a post, listed", () => {
    it("each with who wrote it, its first words as text, and its number", () => {
        const markup = draw(
            <RepliesList replies={[post(3, "bob", "**Yes**, <b>so</b> it is"), post(5, "carol", "", { deleted: true })]} number={(reply) => <i>#{reply.number}</i>} />,
        );
        expect(words(markup)).toBe("@bob Yes, &lt;b&gt;so&lt;/b&gt; it is #3 @carol This post was deleted. #5");
        expect(markup).not.toContain("<b>");
        expect(markup).not.toContain("<strong>");
    });
});

describe("the post a reply answers, shown above it", () => {
    it("who wrote it, its number, and its text as the page draws it", () => {
        const markup = draw(
            <Answered post={post(2, "alice", "the text")} loading={false} error={null} number={<i>#2</i>}>
                <p>the text, drawn</p>
            </Answered>,
        );
        expect(words(markup)).toBe("@alice #2 the text, drawn");
    });
    it("a post with no text to show says why, and its text is not drawn", () => {
        const markup = draw(
            <Answered post={post(2, "alice", "", { hidden: true })} loading={false} error={null} number={<i>#2</i>}>
                <p>must not be drawn</p>
            </Answered>,
        );
        expect(words(markup)).toBe("@alice #2 This post was hidden by a moderator.");
    });
    it("while it is read, and when it could not be", () => {
        expect(words(draw(<Answered loading error={null} />))).toBe("Loading…");
        expect(words(draw(<Answered loading={false} error="the network did not answer" />))).toBe("the network did not answer");
        expect(words(draw(<Answered loading={false} error={null} />))).toBe("That post could not be shown.");
    });
});
