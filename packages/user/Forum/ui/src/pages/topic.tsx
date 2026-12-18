// A topic: its posts in order, a window of them at a time (the first page,
// the page around the post asked for, earlier and later on request), with
// like, reply, flag, edit and the staff's controls; the composer; the
// timeline.
//
// Reading costs no transaction: as posts come into view the plugin is told
// how far the user has read (`mark_read`, a moment after the scrolling
// stops), and it keeps that on the device.
import { CornerUpLeft, EyeOff, Flag, Heart, Lock, Pencil, Pin, Quote, Shield, Trash2 } from "lucide-react";
import { type ComponentProps, type MutableRefObject, type ReactNode, type RefObject, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";

import { Account } from "@/components/account";
import { Card, CategoryTag, Hint, Page, Pill } from "@/components/bits";
import { MentionPicker, mentionsIn, sizeLine, useDraft } from "@/components/composer";
import { JoinButton } from "@/components/join";
import { Markdown } from "@/components/markdown";
import { Avatar, Who } from "@/components/people";
import { Answered, PostNumber, RepliesCount, RepliesList, ReplyMark } from "@/components/replies";
import { type Here, useHere } from "@/hooks/use-community";
import { type Reader, first, seekNear, useConnection } from "@/hooks/use-connection";
import { useCommand, useForum, useRead, useVersion } from "@/hooks/use-forum";
import { ROLE_NAME, ago, count, day } from "@/lib/format";
import { postLink, postPath, postsLink } from "@/lib/handed-link";
import { type Chosen, buttonPlace, chosen, postOfLink, quoteMarkdown, withQuote } from "@/lib/quote";
import { type Drawn, drawing } from "@/lib/rendered";
import { answers, repliesIn } from "@/lib/replies";
import type { Post, Topic } from "@/plugin";
import { cn } from "@shared/lib/utils";
import { Button } from "@shared/shadcn/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuTrigger } from "@shared/shadcn/ui/dropdown-menu";
import { Input } from "@shared/shadcn/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@shared/shadcn/ui/popover";
import { toast } from "@shared/shadcn/ui/sonner";
import { Textarea } from "@shared/shadcn/ui/textarea";

/** Posts in one page of a topic. */
const SIZE = 20;

const REASONS: [number, string][] = [
    [1, "Spam"],
    [2, "Off topic"],
    [3, "Inappropriate"],
    [4, "Something else"],
];

const Act = ({ className, ...rest }: ComponentProps<"button">) => (
    <button
        type="button"
        {...rest}
        className={cn(
            "hover:bg-muted hover:text-foreground inline-flex cursor-pointer items-center gap-[5px] rounded-lg px-[9px] py-[5px] text-[13px] disabled:cursor-not-allowed disabled:opacity-50 [&_svg]:size-4",
            className,
        )}
    />
);

/** Who liked a post: a page at a time. */
const LikedBy = ({ community, topic, post }: { community: number; topic: number; post: Post }) => {
    const { plugin } = useForum();
    const [open, setOpen] = useState(false);
    const version = useVersion("changed", community, topic);
    const list = useConnection(open ? (page) => plugin.call("likes", { community, topic, post: post.number, page }) : null, {
        key: `likes:${community}:${topic}:${post.number}`,
        size: 20,
        version,
    });
    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <Act className="-ml-1.5 px-1.5 tabular-nums" title="Who liked this">
                    {count(post.likes)}
                </Act>
            </PopoverTrigger>
            {open && (
                <PopoverContent align="start" className="max-h-72 w-56 overflow-auto p-2 text-sm">
                    <small className="text-muted-foreground block px-1 pb-1 text-[11px] uppercase tracking-wider">Liked by</small>
                    {list.nodes.map((m) => (
                        <div key={m.no} className="flex items-center gap-2 px-1 py-1">
                            <Avatar account={m.account} size={20} card={false} />
                            <Account name={m.account} />
                        </div>
                    ))}
                    {list.loading && <div className="text-muted-foreground px-1">Loading…</div>}
                    {list.error && <div className="text-destructive px-1">{list.error}</div>}
                    {list.hasMore && (
                        <button type="button" className="text-muted-foreground hover:text-foreground px-1 py-1 text-xs" onClick={list.more}>
                            Show more
                        </button>
                    )}
                </PopoverContent>
            )}
        </Popover>
    );
};

const PostItem = ({
    post,
    topic,
    here,
    parent,
    replies,
    more,
    register,
    onReply,
    read,
}: {
    post: Drawn;
    topic: Topic;
    here: Here;
    /** The post this one answers, when it is among those shown. */
    parent?: Drawn;
    /** The posts shown that answer this one, in order. */
    replies: Drawn[];
    /** Later posts of the topic are not loaded: some of them may answer this one too. */
    more: boolean;
    register: (el: HTMLElement | null) => (() => void) | void;
    onReply: (post: Drawn) => void;
    /** A page of the topic's posts, each with its text drawn. */
    read: Reader<Drawn>;
}) => {
    const { plugin, user } = useForum();
    const liking = useCommand();
    const acting = useCommand();
    const [editing, setEditing] = useState<string | null>(null);
    const [deleting, setDeleting] = useState(false);
    const [showParent, setShowParent] = useState(false);
    const [showReplies, setShowReplies] = useState(false);
    const navigate = useNavigate();
    const community = here.community.id;
    const on = { community, topic: topic.id, post: post.number };
    const mine = !!user && post.author.account === user;
    const staffRole = here.view.staff.find((m) => m.no === post.author.no)?.role;
    const gone = post.deleted || post.unreadable || (post.hidden && !post.text);
    // THE POST THIS ONE ANSWERS: marked on every reply, and shown here on a press. Where it is not among the posts
    // shown (it is on an earlier page), it is read when asked for: the page of the topic it is in.
    const to = answers(post);
    const total = topic.replies + 1;
    const sought = useRead(
        showParent && to !== undefined && !parent
            ? async () => {
                  const found = await seekNear<Drawn>(to, total, (each) => each.number, 1)(read);
                  return found.page.edges.map((edge) => edge.node).find((each) => each.number === to) ?? null;
              }
            : null,
        `answered:${community}:${topic.id}:${to}:${user}`,
    );
    const answered = parent ?? sought.value ?? undefined;
    const numberOf = (n: number) => <PostNumber base={here.base} topic={topic.id} number={n} go={(path) => navigate(path)} />;

    const save = async () => {
        if (editing === null) return;
        const sent = await acting.run(() => plugin.call("edit_post", { ...on, text: editing }));
        if (sent.ok) setEditing(null);
    };

    let body: ReactNode;
    if (post.deleted) body = <p className="text-muted-foreground italic">This post was deleted.</p>;
    else if (post.unreadable) body = <p className="text-muted-foreground italic">This post’s text could not be read.</p>;
    else if (post.hidden && !post.text) body = <p className="text-muted-foreground italic">This post was hidden by a moderator.</p>;
    else if (editing !== null)
        body = (
            <div className="mt-1.5">
                <Textarea value={editing} aria-label="The post's text" className="min-h-[110px] text-[14.5px]" onChange={(e) => setEditing(e.target.value)} />
                <div className="mt-2 flex items-center gap-2">
                    <Hint className="mt-0">{sizeLine(editing)}</Hint>
                    <span className="flex-1" />
                    <Button variant="outline" size="sm" onClick={() => setEditing(null)}>
                        Cancel
                    </Button>
                    <Button size="sm" disabled={acting.pending || !editing.trim()} onClick={() => void save()}>
                        {acting.pending ? "Saving…" : "Save edit"}
                    </Button>
                </div>
            </div>
        );
    else
        body = (
            <>
                {post.hidden && (
                    <div className="border-warn bg-warn/10 my-2 rounded-r-lg border-l-[3px] px-3 py-2 text-[13px]">
                        Hidden from members. Staff and the author still see it.
                    </div>
                )}
                <Markdown html={post.html} of={{ number: post.number, author: post.author.account }} />
            </>
        );

    return (
        <article
            ref={register}
            id={`p${post.number}`}
            data-number={post.number}
            data-testid="post"
            className="grid scroll-mt-[70px] grid-cols-[46px_minmax(0,1fr)] gap-3.5 border-t py-4"
        >
            <div>
                <Avatar account={post.author.account} size={46} />
            </div>
            <div>
                <div className="flex flex-wrap items-baseline gap-2">
                    <Who account={post.author.account} />
                    {!!staffRole && staffRole <= 2 && (
                        <Pill tone="staff">
                            <Shield />
                            {ROLE_NAME[staffRole]}
                        </Pill>
                    )}
                    {to !== undefined && <ReplyMark to={to} author={answered?.author.account} open={showParent} onToggle={() => setShowParent((was) => !was)} />}
                    <span className="text-muted-foreground ml-auto whitespace-nowrap text-[12.5px]">
                        {post.edited > 0 && (
                            <span title={`Edited ${day(post.edited)}`}>
                                <Pencil className="mr-1 inline size-3.5 align-[-2px]" aria-label="Edited" />
                            </span>
                        )}
                        <span title={day(post.time)}>{ago(post.time)}</span>
                        <span aria-hidden> · </span>
                        {numberOf(post.number)}
                    </span>
                </div>
                {showParent && to !== undefined && (
                    <Answered post={answered} loading={sought.loading} error={sought.error} number={numberOf(to)}>
                        {answered && <Markdown html={answered.html} of={{ number: answered.number, author: answered.author.account }} />}
                    </Answered>
                )}
                {body}
                {!gone && editing === null && (
                    <div className="text-muted-foreground mt-1.5 flex flex-wrap items-center gap-0.5">
                        <Act
                            aria-pressed={post.liked}
                            aria-label={post.liked ? "Remove your like" : "Like"}
                            title={here.canPost ? undefined : "Members in good standing can like"}
                            disabled={!here.canPost || liking.pending}
                            className={cn(post.liked && "text-like [&_svg]:fill-current", liking.pending && "animate-pulse")}
                            onClick={() => void liking.run(() => plugin.call("like", { ...on, on: !post.liked }))}
                        >
                            <Heart />
                        </Act>
                        {post.likes > 0 && <LikedBy community={community} topic={topic.id} post={post} />}
                        <RepliesCount n={replies.length} more={more} open={showReplies} onToggle={() => setShowReplies((was) => !was)} />
                        {here.canPost && !topic.closed && (
                            <Act onClick={() => onReply(post)}>
                                <CornerUpLeft />
                                Reply
                            </Act>
                        )}
                        {(mine || here.isStaff) && here.canPost && (
                            <Act onClick={() => setEditing(post.text)}>
                                <Pencil />
                                Edit
                            </Act>
                        )}
                        {!mine && here.canPost && (
                            <DropdownMenu>
                                <DropdownMenuTrigger asChild>
                                    <Act title="Flag for the moderators" aria-label="Flag for the moderators" disabled={acting.pending}>
                                        <Flag />
                                    </Act>
                                </DropdownMenuTrigger>
                                <DropdownMenuContent align="start">
                                    <DropdownMenuLabel>Flag for the moderators</DropdownMenuLabel>
                                    {REASONS.map(([reason, label]) => (
                                        <DropdownMenuItem
                                            key={reason}
                                            onSelect={() =>
                                                void acting.run(() => plugin.call("flag", { ...on, reason })).then((sent) => {
                                                    if (sent.ok) toast.success("Flagged for the moderators");
                                                })
                                            }
                                        >
                                            {label}
                                        </DropdownMenuItem>
                                    ))}
                                </DropdownMenuContent>
                            </DropdownMenu>
                        )}
                        {here.isStaff && here.canPost && !mine && (
                            <Act disabled={acting.pending} onClick={() => void acting.run(() => plugin.call("hide_post", { ...on, hidden: !post.hidden }))}>
                                <EyeOff />
                                {post.hidden ? "Unhide" : "Hide"}
                            </Act>
                        )}
                        {(mine || here.isStaff) &&
                            here.canPost &&
                            (deleting ? (
                                <>
                                    <span className="px-1 text-[13px]">Delete this post?</span>
                                    <Act
                                        className="text-destructive"
                                        disabled={acting.pending}
                                        onClick={() => void acting.run(() => plugin.call("delete_post", on)).then(() => setDeleting(false))}
                                    >
                                        Delete
                                    </Act>
                                    <Act onClick={() => setDeleting(false)}>Keep</Act>
                                </>
                            ) : (
                                <Act title="Delete" aria-label="Delete" onClick={() => setDeleting(true)}>
                                    <Trash2 />
                                </Act>
                            ))}
                        {(liking.pending || acting.pending) && <span className="px-1 text-xs">Sent, waiting for a block…</span>}
                    </div>
                )}
                {showReplies && replies.length > 0 && <RepliesList replies={replies} number={(reply) => numberOf(reply.number)} />}
            </div>
        </article>
    );
};

/**
 * "QUOTE", BY THE WORDS A READER SELECTED IN A POST (lib/quote.ts: which words, and where the button goes). It is
 * there while words of ONE post's text are selected, and a press puts them into the reply as a quote of that post.
 * With a mouse it waits for the button to be let go (the selection is still being made until then).
 */
const QuoteButton = ({ onQuote }: { onQuote: (picked: Chosen) => void }) => {
    const [shown, setShown] = useState<{ picked: Chosen; left: number; top: number } | null>(null);
    const button = useRef<HTMLButtonElement | null>(null);
    /** What was chosen when the button was pressed: a press may take the selection away (a finger's does) before it ends. */
    const held = useRef<Chosen | null>(null);
    useEffect(() => {
        // (A mouse's button is down: the selection is still being made.)
        let selecting = false;
        const look = () => {
            if (held.current) return;
            const selection = document.getSelection();
            const picked = selecting ? undefined : chosen(selection);
            if (!picked || !selection?.rangeCount) return setShown(null);
            const box = selection.getRangeAt(0).getBoundingClientRect();
            if (!box.width && !box.height) return setShown(null);
            // (A finger, or a phone's window whatever points at it: under the selection. lib/quote.ts `buttonPlace`.)
            const touch = window.matchMedia("(pointer: coarse)").matches || window.innerWidth < 768;
            const bar = document.querySelector("header")?.getBoundingClientRect().bottom ?? 0;
            const size = { width: button.current?.offsetWidth || 104, height: button.current?.offsetHeight || 44 };
            setShown({ picked, ...buttonPlace(box, size, { width: window.innerWidth, height: window.innerHeight, top: Math.max(0, bar) + 4 }, touch) });
        };
        const press = (event: PointerEvent) => {
            selecting = event.pointerType === "mouse" && !button.current?.contains(event.target as Node);
        };
        const release = (event: PointerEvent) => {
            selecting = false;
            // (A press of the button ends in its click, which is told first; one that was called off ends here.)
            if (held.current && event.type === "pointerup") return void requestAnimationFrame(() => ((held.current = null), look()));
            held.current = null;
            look();
        };
        document.addEventListener("selectionchange", look);
        document.addEventListener("pointerdown", press, true);
        document.addEventListener("pointerup", release, true);
        document.addEventListener("pointercancel", release, true);
        window.addEventListener("scroll", look, { capture: true, passive: true });
        window.addEventListener("resize", look);
        return () => {
            document.removeEventListener("selectionchange", look);
            document.removeEventListener("pointerdown", press, true);
            document.removeEventListener("pointerup", release, true);
            document.removeEventListener("pointercancel", release, true);
            window.removeEventListener("scroll", look, { capture: true });
            window.removeEventListener("resize", look);
        };
    }, []);
    // (Always in the page, so that its own size is known before it is first placed; not drawn until words are chosen.)
    return (
        <button
            ref={button}
            type="button"
            data-testid="quote-button"
            style={{ left: shown?.left ?? 0, top: shown?.top ?? 0 }}
            className={cn(
                "bg-primary text-primary-foreground fixed z-40 min-h-[44px] min-w-[44px] cursor-pointer items-center gap-1.5 rounded-lg px-3.5 text-[14px] font-medium shadow-lg [&_svg]:size-4",
                shown ? "inline-flex" : "hidden",
            )}
            onPointerDown={(event) => {
                // (A press must not take the selection away before it is read.)
                event.preventDefault();
                held.current = shown?.picked ?? null;
            }}
            onMouseDown={(event) => event.preventDefault()}
            onClick={(event) => {
                event.stopPropagation();
                const picked = held.current ?? shown?.picked;
                held.current = null;
                if (!picked) return;
                onQuote(picked);
                document.getSelection()?.removeAllRanges();
                setShown(null);
            }}
        >
            <Quote />
            Quote
        </button>
    );
};

const Composer = ({
    topic,
    here,
    replyTo,
    onReplyTo,
    areaRef,
    addRef,
}: {
    topic: Topic;
    here: Here;
    replyTo: Drawn | null;
    onReplyTo: (post: Drawn | null) => void;
    areaRef: RefObject<HTMLTextAreaElement | null>;
    /** Set here while a reply can be written: adds a quote to the reply's text. Says whether the reply was empty before. */
    addRef: MutableRefObject<((quote: string) => boolean) | null>;
}) => {
    const { plugin, user } = useForum();
    const { run, pending } = useCommand();
    const community = here.community.id;
    const able = !!user && here.canPost && !topic.closed;
    const draft = useDraft(community, topic.id, able);
    const [picked, setPicked] = useState<string[]>([]);
    // A quote just added: the reply's field is brought into view with the caret after the quote, once it is drawn.
    const [quoted, setQuoted] = useState(0);
    const text = draft.text;
    const setDraft = draft.set;
    useEffect(() => {
        addRef.current = able
            ? (quote) => {
                  setDraft("", withQuote(text, quote));
                  setQuoted((n) => n + 1);
                  return !text.trim();
              }
            : null;
        return () => {
            addRef.current = null;
        };
    }, [addRef, able, text, setDraft]);
    useLayoutEffect(() => {
        const area = areaRef.current;
        if (!quoted || !area) return;
        area.focus({ preventScroll: true });
        area.setSelectionRange(area.value.length, area.value.length);
        area.scrollTop = area.scrollHeight;
        area.scrollIntoView({ block: "center" });
    }, [quoted, areaRef]);

    if (user === undefined) return null;
    const quiet = (children: ReactNode) => (
        <Card className="text-muted-foreground mt-[22px] flex items-center gap-2.5 p-3.5 [&>svg]:size-4">{children}</Card>
    );
    if (!user) return quiet("Sign in to reply.");
    if (topic.closed)
        return quiet(
            <>
                <Lock /> This topic is closed. It accepts no new replies.
            </>,
        );
    if (here.banned) return quiet("Your account is banned from this community.");
    if (!here.isMember)
        return quiet(
            <>
                <span>
                    {here.community.invite_only && !here.invited ? "Only members can reply. Joining is by invitation." : "Join this community to reply."}
                </span>
                <span className="flex-1" />
                <JoinButton here={here} />
            </>,
        );
    if (here.silencedUntil) return quiet(`You are silenced here until ${day(here.silencedUntil)}.`);

    const send = async () => {
        const text = draft.text;
        const sent = await run(() =>
            plugin.call("reply", {
                community,
                topic: topic.id,
                reply_to: replyTo?.number ?? 0,
                mentions: mentionsIn(text, picked),
                text,
            }),
        );
        if (!sent.ok) return;
        // The reply itself is drawn when the plugin says the topic changed.
        draft.clear();
        setPicked([]);
        onReplyTo(null);
        toast.success("Reply posted");
    };
    return (
        <Card className="mt-[22px] p-3.5" data-testid="composer">
            <div className="mb-2 flex items-center gap-2.5">
                <Avatar account={user} size={28} card={false} />
                <span className="text-muted-foreground">
                    {replyTo ? (
                        <>
                            Replying to post {replyTo.number} by <Account name={replyTo.author.account} />{" "}
                            <button type="button" className="underline" onClick={() => onReplyTo(null)}>
                                reply to the topic instead
                            </button>
                        </>
                    ) : (
                        "Replying to the topic"
                    )}
                </span>
            </div>
            <Textarea
                ref={areaRef}
                value={draft.text}
                aria-label="Your reply"
                className="min-h-[110px] text-[14.5px]"
                placeholder="Write a reply. Markdown works: **bold**, *italic*, `code`, > quote, - lists. Select words in a post to quote them."
                onChange={(e) => draft.set("", e.target.value)}
            />
            <div className="mt-2">
                <MentionPicker
                    community={community}
                    picked={mentionsIn(draft.text, picked)}
                    onPick={(account) => {
                        setPicked((before) => [...before.filter((a) => a !== account), account]);
                        draft.set("", `${draft.text}${draft.text && !/\s$/.test(draft.text) ? " " : ""}@${account} `);
                        areaRef.current?.focus();
                    }}
                    onDrop={(account) => setPicked((before) => before.filter((a) => a !== account))}
                />
            </div>
            <div className="mt-2 flex items-center gap-2.5">
                <Hint className="mt-0">
                    {draft.text ? sizeLine(draft.text) : "Text only for now."} An @name is shown as an account only for members you picked with
                    “Mention”.
                </Hint>
                <span className="flex-1" />
                <Button size="lg" disabled={pending || !draft.text.trim()} onClick={() => void send()}>
                    <CornerUpLeft />
                    {pending ? "Posting, waiting for a block…" : "Reply"}
                </Button>
            </div>
        </Card>
    );
};

/** The title, with its change (the author and staff). */
const Title = ({ topic, here }: { topic: Topic; here: Here }) => {
    const { plugin, user } = useForum();
    const { run, pending } = useCommand();
    const [editing, setEditing] = useState<{ title: string; category: number } | null>(null);
    const may = here.canPost && (here.isStaff || topic.author.account === user);
    if (editing)
        return (
            <div className="flex flex-1 flex-wrap items-center gap-2">
                <Input value={editing.title} aria-label="Title" maxLength={200} className="min-w-[240px] flex-1" onChange={(e) => setEditing({ ...editing, title: e.target.value })} />
                <select
                    aria-label="Category"
                    value={editing.category}
                    onChange={(e) => setEditing({ ...editing, category: Number(e.target.value) })}
                    className="border-input rounded-lg border bg-transparent px-2.5 py-1.5"
                >
                    {here.categories.map((c) => (
                        <option key={c.id} value={c.id}>
                            {c.name}
                        </option>
                    ))}
                </select>
                <Button variant="outline" onClick={() => setEditing(null)}>
                    Cancel
                </Button>
                <Button
                    disabled={pending || !editing.title.trim()}
                    onClick={() =>
                        void run(() =>
                            plugin.call("edit_topic", { community: here.community.id, topic: topic.id, title: editing.title.trim(), category: editing.category }),
                        ).then((sent) => {
                            if (sent.ok) setEditing(null);
                        })
                    }
                >
                    {pending ? "Saving…" : "Save"}
                </Button>
            </div>
        );
    return (
        <div>
            <h1 className="text-2xl font-semibold leading-tight tracking-tight">
                {topic.closed && <Lock className="mr-1.5 inline size-5 align-[-2px]" aria-label="Closed" />}
                {topic.title}
                {may && (
                    <button
                        type="button"
                        title="Change the title or the category"
                        aria-label="Change the title or the category"
                        className="text-muted-foreground hover:text-foreground ml-2 align-middle"
                        onClick={() => setEditing({ title: topic.title, category: topic.category })}
                    >
                        <Pencil className="size-4" />
                    </button>
                )}
            </h1>
            <div className="mt-1.5 flex items-center gap-2.5">
                <CategoryTag category={here.category(topic.category)} />
                {topic.pinned && (
                    <Pill>
                        <Pin />
                        Pinned
                    </Pill>
                )}
                {topic.unlisted && <Pill tone="warn">Unlisted</Pill>}
            </div>
        </div>
    );
};

const StaffControls = ({ topic, here }: { topic: Topic; here: Here }) => {
    const { plugin } = useForum();
    const { run, pending } = useCommand();
    const set = (change: Partial<Pick<Topic, "pinned" | "closed" | "unlisted">>) =>
        void run(() =>
            plugin.call("set_topic_flags", {
                community: here.community.id,
                topic: topic.id,
                pinned: topic.pinned,
                closed: topic.closed,
                unlisted: topic.unlisted,
                ...change,
            }),
        );
    return (
        <div className="mt-3.5 grid gap-1.5">
            <Button size="sm" variant="outline" disabled={pending} onClick={() => set({ pinned: !topic.pinned })}>
                <Pin />
                {topic.pinned ? "Unpin" : "Pin"}
            </Button>
            <Button size="sm" variant="outline" disabled={pending} onClick={() => set({ closed: !topic.closed })}>
                <Lock />
                {topic.closed ? "Reopen" : "Close"}
            </Button>
            <Button size="sm" variant="outline" disabled={pending} onClick={() => set({ unlisted: !topic.unlisted })}>
                <EyeOff />
                {topic.unlisted ? "List" : "Unlist"}
            </Button>
            {pending && <span className="text-xs">Sent, waiting for a block…</span>}
        </div>
    );
};

const TopicBody = ({ topic, asked }: { topic: Topic; asked: number }) => {
    const here = useHere();
    const { plugin, user } = useForum();
    const community = here.community.id;
    const total = topic.replies + 1;
    const base = `${here.base}/t/${topic.id}`;

    // Where the window of posts starts: the post asked for, else where the user left off.
    const [anchor, setAnchor] = useState(() => asked || (topic.read > 1 ? Math.min(topic.read, total) : 1));
    const version = useVersion("changed", community, topic.id);
    const seek = useMemo(() => seekNear<Drawn>(anchor, total, (post) => post.number, SIZE), [anchor, total]);
    // EVERY PAGE OF POSTS COMES WITH ITS TEXTS DRAWN (lib/rendered.ts): the plugin's `posts`, then its `render`, which
    // is told the address of this topic's posts and who wrote each post the page has had.
    const topicLink = useMemo(() => postsLink(here.base, topic.id), [here.base, topic.id]);
    const wrote = useRef(new Map<number, string>());
    const readDrawn = useMemo<Reader<Drawn>>(() => {
        const draw = drawing(plugin, topicLink, wrote.current);
        return (page) => plugin.call("posts", { community, topic: topic.id, page }).then(draw);
    }, [plugin, community, topic.id, topicLink]);
    const posts = useConnection(readDrawn, {
        key: `posts:${community}:${topic.id}:${anchor}:${user}`,
        size: SIZE,
        version,
        seek,
    });

    // The post asked for: scrolled to once it is shown; sought when it is not among those shown.
    const target = asked || (anchor > 1 ? anchor : 0);
    const scrolled = useRef(0);
    useEffect(() => {
        if (!target || posts.loading || scrolled.current === target) return;
        if (posts.nodes.some((post) => post.number === target)) {
            scrolled.current = target;
            document.getElementById(`p${target}`)?.scrollIntoView({ block: "start" });
        } else if (asked && asked !== anchor) setAnchor(asked);
        else scrolled.current = target;
    }, [target, asked, anchor, posts.loading, posts.nodes]);

    // What is in view: the timeline's number, and how far the user has read.
    const [current, setCurrent] = useState(anchor);
    const visible = useRef(new Set<number>());
    const elements = useRef(new Set<HTMLElement>());
    const observer = useRef<IntersectionObserver | null>(null);
    const read = useRef({ seen: topic.read, told: topic.read, timer: 0 });
    const signedIn = !!user;
    useEffect(() => {
        const tell = () => {
            const r = read.current;
            if (!signedIn || r.seen <= r.told) return;
            r.told = r.seen;
            // On the device: no transaction.
            void plugin.call("mark_read", { community, topic: topic.id, post: r.seen }).catch(() => undefined);
        };
        const r = read.current;
        const seen = visible.current;
        const o = new IntersectionObserver(
            (entries) => {
                for (const entry of entries) {
                    const number = Number((entry.target as HTMLElement).dataset.number);
                    if (entry.isIntersecting) {
                        seen.add(number);
                        if (number > r.seen) r.seen = number;
                    } else seen.delete(number);
                }
                if (seen.size) setCurrent(Math.min(...seen));
                window.clearTimeout(r.timer);
                r.timer = window.setTimeout(tell, 800);
            },
            { rootMargin: "-60px 0px -15% 0px" },
        );
        observer.current = o;
        elements.current.forEach((el) => o.observe(el));
        return () => {
            o.disconnect();
            observer.current = null;
            window.clearTimeout(r.timer);
            tell();
        };
    }, [plugin, community, topic.id, signedIn]);
    const register = useCallback((el: HTMLElement | null) => {
        if (!el) return;
        elements.current.add(el);
        observer.current?.observe(el);
        return () => {
            elements.current.delete(el);
            visible.current.delete(Number(el.dataset.number));
            observer.current?.unobserve(el);
        };
    }, []);

    const [replyTo, setReplyTo] = useState<Drawn | null>(null);
    const area = useRef<HTMLTextAreaElement | null>(null);
    const navigate = useNavigate();
    const addQuote = useRef<((quote: string) => boolean) | null>(null);
    const mayReply = !!user && here.canPost && !topic.closed;
    const byNumber = useMemo(() => new Map(posts.nodes.map((post) => [post.number, post])), [posts.nodes]);
    const answering = useMemo(() => repliesIn(posts.nodes), [posts.nodes]);
    const none = useMemo<Drawn[]>(() => [], []);
    const repliesTo = useMemo(
        () => new Map([...answering].map(([to, numbers]) => [to, numbers.map((n) => byNumber.get(n)).filter((post): post is Drawn => !!post)])),
        [answering, byNumber],
    );

    /** "Quote": the words chosen go into the reply as a quote of their post; a reply that was empty answers that post. */
    const quote = (picked: Chosen) => {
        const fresh = addQuote.current?.(quoteMarkdown(picked.author, postLink(here.base, topic.id, picked.number), picked.words));
        const of = byNumber.get(picked.number);
        if (fresh && !replyTo && of) setReplyTo(of);
    };
    // A LINK IN A POST'S TEXT TO A POST OF THIS TOPIC (a quote's first line): a plain press goes there in this page.
    // Heard on the window as the press goes DOWN the page, before the dock's library (common-lib dock.ts), which
    // takes a link that opens a tab of its own and asks the dock for one. Any other press of it (a new tab, a new
    // window) is left to the browser and the dock, with the post's address in Home.
    useEffect(() => {
        const toPost = (event: MouseEvent) => {
            if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
            const link = (event.target as Element | null)?.closest?.(".md a[href]");
            const number = link ? postOfLink(link.getAttribute("href") ?? "", topicLink) : undefined;
            if (number === undefined) return;
            event.preventDefault();
            event.stopPropagation();
            navigate(postPath(here.base, topic.id, number));
            document.getElementById(`p${number}`)?.scrollIntoView({ block: "start" });
        };
        window.addEventListener("click", toPost, true);
        return () => window.removeEventListener("click", toPost, true);
    }, [navigate, here.base, topic.id, topicLink]);

    return (
        <Page>
            <div className="flex items-start gap-2.5">
                <Title topic={topic} here={here} />
            </div>
            <div className="mt-2 grid grid-cols-1 gap-7 md:grid-cols-[minmax(0,1fr)_120px]">
                <div>
                    {mayReply && <QuoteButton onQuote={quote} />}
                    {posts.hasEarlier && (
                        <div className="border-t py-3 text-center">
                            <Button variant="outline" size="sm" disabled={posts.busy !== null} onClick={posts.earlier}>
                                {posts.busy === "earlier" ? "Loading…" : "Show earlier posts"}
                            </Button>
                        </div>
                    )}
                    {posts.nodes.map((post) => (
                        <PostItem
                            key={post.number}
                            post={post}
                            topic={topic}
                            here={here}
                            parent={byNumber.get(post.reply_to)}
                            replies={repliesTo.get(post.number) ?? none}
                            more={posts.hasMore}
                            register={register}
                            read={readDrawn}
                            onReply={(to) => {
                                setReplyTo(to);
                                area.current?.focus();
                            }}
                        />
                    ))}
                    {posts.loading && <p className="text-muted-foreground border-t py-10 text-center">Loading…</p>}
                    {posts.error && (
                        <p role="alert" className="text-destructive border-t py-3">
                            {posts.error}
                        </p>
                    )}
                    {posts.hasMore && (
                        <div className="border-t py-3 text-center">
                            <Button variant="outline" size="sm" disabled={posts.busy !== null} onClick={posts.more}>
                                {posts.busy === "more" ? "Loading…" : "Show later posts"}
                            </Button>
                        </div>
                    )}
                    <Composer topic={topic} here={here} replyTo={replyTo} onReplyTo={setReplyTo} areaRef={area} addRef={addQuote} />
                </div>
                <div className="text-muted-foreground sticky top-[76px] hidden self-start border-l-2 py-1 pl-3 text-[12.5px] md:block" data-testid="timeline">
                    <Link to={`${base}/1`} title="To the first post">
                        <b className="text-foreground block text-sm tabular-nums">
                            {Math.min(current, total)} / {total}
                        </b>
                        {day(topic.created)}
                    </Link>
                    <div style={{ height: Math.min(160, 30 + total * 12) }} />
                    <Link to={`${base}/${total}`} title="To the last post">
                        {ago(topic.bumped)} ago
                    </Link>
                    {here.isStaff && here.canPost && <StaffControls topic={topic} here={here} />}
                </div>
            </div>
        </Page>
    );
};

export const TopicPage = () => {
    const here = useHere();
    const { plugin, ahead, user } = useForum();
    const params = useParams();
    const id = Number(params.topic) || 0;
    const asked = Math.max(0, Math.floor(Number(params.post) || 0));
    const community = here.community.id;
    const version = useVersion("changed", community, id);
    const { value: topic, error, loading } = useRead(() => plugin.call("topic", { community, topic: id }), `topic:${community}:${id}:${user}`, version);
    // The topic's first posts are asked for WITH the topic, not after it has answered: where the window starts
    // depends on the topic (how far the user has read), but it is nearly always these, and one round trip is saved.
    // (Exactly the request TopicBody's window makes first when it starts at the top: hooks/use-connection.ts seekNear.)
    useEffect(() => {
        if (asked <= SIZE) void ahead("posts", { community, topic: id, page: first(SIZE) }).catch(() => undefined);
    }, [ahead, community, id, asked, user]);
    if (error)
        return (
            <Page>
                <p role="alert" className="text-destructive">
                    {error}
                </p>
            </Page>
        );
    if (loading || topic === undefined) return <Page className="text-muted-foreground">Loading…</Page>;
    if (!topic) return <Page className="text-muted-foreground">No such topic.</Page>;
    // (Another topic is another window of posts and another draft.)
    return <TopicBody key={`${community}:${topic.id}`} topic={topic} asked={asked} />;
};
