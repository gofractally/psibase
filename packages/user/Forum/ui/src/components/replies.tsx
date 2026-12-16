// WHO ANSWERS WHOM, DRAWN: the mark on a reply ("↪ @name", which opens the post it answers right there), the count
// under a post ("3 replies", which opens them), and a post's number ("#3"), which is its link. The rules are
// ../lib/replies.ts; the link's address is ../lib/handed-link.ts.
import { CornerUpLeft, MessageSquare } from "lucide-react";
import type { MouseEvent, ReactNode } from "react";

import { Account } from "@/components/account";
import { postLink, postPath } from "@/lib/handed-link";
import { excerpt, repliesLabel } from "@/lib/replies";
import { cn } from "@shared/lib/utils";

type At = { protocol: string; host: string };
/** As much of a post as these draw. */
export type Shown = { number: number; author: { account: string }; text: string; deleted: boolean; hidden: boolean; unreadable: boolean };

/**
 * A POST'S NUMBER, WHICH IS ITS LINK: "#3". The address in it is the post's address IN HOME (what a person copies,
 * or opens in another tab); a plain press stays in the page and goes there by the page's own router (`go`).
 */
export const PostNumber = ({
    base,
    topic,
    number,
    go,
    at,
    className,
}: {
    base: string;
    topic: number;
    number: number;
    go: (path: string) => void;
    at?: At;
    className?: string;
}) => (
    <a
        href={postLink(base, topic, number, at)}
        data-testid="post-number"
        title={`Link to post ${number}`}
        className={cn("hover:text-foreground whitespace-nowrap tabular-nums hover:underline", className)}
        onClick={(event: MouseEvent<HTMLAnchorElement>) => {
            // (Another tab, another window, a download: the browser's, with the address in Home.)
            if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
            event.preventDefault();
            go(postPath(base, topic, number));
        }}
    >
        #{number}
    </a>
);

/** THE MARK ON A REPLY: whom it answers. A press shows that post above this one's text, and hides it again. */
export const ReplyMark = ({ to, author, open, onToggle }: { to: number; author?: string; open: boolean; onToggle: () => void }) => (
    <button
        type="button"
        data-testid="reply-mark"
        aria-expanded={open}
        aria-label={author ? `In reply to ${author}, post ${to}` : `In reply to post ${to}`}
        title={open ? "Hide the post this answers" : "Show the post this answers"}
        className={cn(
            "text-muted-foreground hover:text-foreground hover:bg-muted inline-flex cursor-pointer items-center gap-1 whitespace-nowrap rounded-full border px-2 py-px text-[11.5px] [&_svg]:size-3",
            open && "bg-muted text-foreground",
        )}
        onClick={onToggle}
    >
        <CornerUpLeft />
        {author ? <Account name={author} className="text-[1em]" /> : `#${to}`}
    </button>
);

/** THE COUNT UNDER A POST: how many of the posts shown answer it. A press lists them, and hides them again. */
export const RepliesCount = ({ n, more, open, onToggle, className }: { n: number; more: boolean; open: boolean; onToggle: () => void; className?: string }) =>
    n > 0 ? (
        <button
            type="button"
            data-testid="replies-count"
            aria-expanded={open}
            title={open ? "Hide the replies" : "Show the replies"}
            className={cn(
                "hover:bg-muted hover:text-foreground inline-flex cursor-pointer items-center gap-[5px] rounded-lg px-[9px] py-[5px] text-[13px] [&_svg]:size-4",
                open && "bg-muted text-foreground",
                className,
            )}
            onClick={onToggle}
        >
            <MessageSquare />
            {repliesLabel(n, more)}
        </button>
    ) : null;

/** What a post that has no text to show says in a list. */
const gone = (post: Shown): string | undefined =>
    post.deleted ? "This post was deleted." : post.unreadable ? "This post’s text could not be read." : post.hidden && !post.text ? "This post was hidden by a moderator." : undefined;

/** THE REPLIES TO A POST, as a list: who, the first words, and the reply's number, which goes to it. */
export const RepliesList = ({ replies, number }: { replies: readonly Shown[]; number: (post: Shown) => ReactNode }) => (
    <ul data-testid="replies-list" className="bg-muted/40 mt-2 grid gap-1.5 rounded-lg border px-3 py-2 text-[13.5px]">
        {replies.map((reply) => (
            <li key={reply.number} className="flex min-w-0 items-baseline gap-2">
                <Account name={reply.author.account} />
                <span className={cn("min-w-0 flex-1 truncate", gone(reply) && "text-muted-foreground italic")}>{gone(reply) ?? excerpt(reply.text)}</span>
                <span className="text-muted-foreground text-[12.5px]">{number(reply)}</span>
            </li>
        ))}
    </ul>
);

/** THE POST A REPLY ANSWERS, shown above the reply's own text. `children`: its text as the page draws a post's. */
export const Answered = ({ post, loading, error, number, children }: { post?: Shown; loading: boolean; error: string | null; number?: ReactNode; children?: ReactNode }) => (
    <div data-testid="answered" className="bg-muted/40 mt-2 rounded-lg border-l-[3px] px-3 py-2 text-[13.5px]">
        {post ? (
            <>
                <div className="text-muted-foreground flex items-baseline gap-2 text-[12.5px]">
                    <Account name={post.author.account} />
                    <span className="ml-auto">{number}</span>
                </div>
                {gone(post) ? <p className="text-muted-foreground italic">{gone(post)}</p> : children}
            </>
        ) : loading ? (
            <p className="text-muted-foreground">Loading…</p>
        ) : (
            <p role="alert" className="text-muted-foreground">
                {error ?? "That post could not be shown."}
            </p>
        )}
    </div>
);
