// A community's front page: Latest, New, Unread, Top and Categories.
//
// Latest is the plugin's order. New, Unread and Top are worked out HERE,
// from the pages of topics read so far and each topic's read mark
// (`Topic.read`, kept on the device by the plugin): version 1 has no kept
// ranking, so they are of what has been fetched and say so.
import { Lock, Pin, Plus, Shield } from "lucide-react";
import { useMemo, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";

import { Card, CategoryTag, FieldLabel, Hint, ListFoot, Page, Pill, Tab, Td, Th } from "@/components/bits";
import { sizeLine, useDraft } from "@/components/composer";
import { JoinBanner } from "@/components/join";
import { Avatar } from "@/components/people";
import { useHere } from "@/hooks/use-community";
import { useConnection } from "@/hooks/use-connection";
import { useCommand, useForum, useVersion } from "@/hooks/use-forum";
import { ago, count, day } from "@/lib/format";
import type { Category, Topic } from "@/plugin";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { toast } from "@shared/shadcn/ui/sonner";
import { Textarea } from "@shared/shadcn/ui/textarea";

const TABS = [
    ["latest", "Latest"],
    ["new", "New"],
    ["unread", "Unread"],
    ["top", "Top"],
    ["categories", "Categories"],
] as const;
type TabName = (typeof TABS)[number][0];

/** Posts of a topic the user has not seen on this device; 0 for a topic never opened (that one is "new"). */
export const unreadOf = (t: Topic) => (t.read > 0 ? Math.max(0, t.replies + 1 - t.read) : 0);

const TopicRow = ({ topic: t, base, category, signedIn }: { topic: Topic; base: string; category?: Category; signedIn: boolean }) => {
    const unread = unreadOf(t);
    return (
        <tr className="hover:[&>td]:bg-muted/45" data-testid="topic-row">
            <Td>
                <Link to={`${base}/t/${t.id}`}>
                    {t.pinned && <Pin className="text-muted-foreground mr-1 inline size-4 align-[-2px]" aria-label="Pinned" />}
                    {t.closed && <Lock className="text-muted-foreground mr-1 inline size-4 align-[-2px]" aria-label="Closed" />}
                    <span className="hover:text-link text-[15.5px] font-medium max-md:text-[17px]">{t.title}</span>
                </Link>
                {t.unlisted && (
                    <Pill tone="warn" className="ml-1.5">
                        Unlisted
                    </Pill>
                )}
                {signedIn && unread > 0 && (
                    <Link
                        to={`${base}/t/${t.id}/${t.read + 1}`}
                        title={`${unread} unread`}
                        className="bg-new ml-1.5 inline-grid h-[18px] min-w-[18px] place-items-center rounded-full px-[5px] align-[2px] text-[11px] font-bold text-white"
                    >
                        {unread}
                    </Link>
                )}
                {signedIn && t.read === 0 && <span className="text-new ml-1.5 align-[1px] text-[11px] font-semibold">new</span>}
                <div className="mt-[3px]">
                    <CategoryTag category={category} />
                </div>
            </Td>
            <Td className="hidden md:table-cell">
                <div className="flex">
                    {t.posters.map((p, i) => (
                        <span key={p.no} className={i ? "-ml-1.5" : undefined}>
                            <Avatar account={p.account} size={26} />
                        </span>
                    ))}
                </div>
            </Td>
            <Td className="text-center tabular-nums">{count(t.replies)}</Td>
            <Td className="hidden text-center tabular-nums md:table-cell">{t.likes ? count(t.likes) : ""}</Td>
            <Td className="text-muted-foreground text-center tabular-nums" title={day(t.bumped)}>
                {ago(t.bumped)}
            </Td>
        </tr>
    );
};

/** A new topic: a title, a category, a first post. Its draft is the community's "topic 0". */
const NewTopic = ({ category, close }: { category: number; close: () => void }) => {
    const here = useHere();
    const { plugin } = useForum();
    const { run, pending } = useCommand();
    const community = here.community.id;
    const draft = useDraft(community, 0, true);
    const open = here.categories.filter((c) => !c.staff_only || here.isStaff);
    const [chosen, setChosen] = useState(category);
    const picked = open.some((c) => c.id === chosen) ? chosen : (open[0]?.id ?? 0);
    const ready = draft.title.trim() !== "" && draft.text.trim() !== "" && picked !== 0;
    const send = async () => {
        const sent = await run(() => plugin.call("new_topic", { community, category: picked, title: draft.title.trim(), text: draft.text }));
        if (!sent.ok) return;
        draft.clear();
        toast.success("Topic posted");
        close();
    };
    return (
        <Card className="mb-4 p-3.5" data-testid="new-topic">
            <FieldLabel htmlFor="t-title" className="mt-0">
                New topic
            </FieldLabel>
            <Input id="t-title" value={draft.title} maxLength={200} placeholder="What is it about, in one line?" onChange={(e) => draft.set(e.target.value, draft.text)} />
            <div className="mt-2 flex items-center gap-2.5">
                <label htmlFor="t-cat" className="text-muted-foreground">
                    Category
                </label>
                <select
                    id="t-cat"
                    value={picked}
                    onChange={(e) => setChosen(Number(e.target.value))}
                    className="border-input rounded-lg border bg-transparent px-2.5 py-1.5"
                >
                    {open.map((c) => (
                        <option key={c.id} value={c.id}>
                            {c.name}
                        </option>
                    ))}
                </select>
                {open.length === 0 && <span className="text-muted-foreground">This community has no category you may start a topic in.</span>}
            </div>
            <Textarea
                value={draft.text}
                aria-label="The first post"
                className="mt-2 min-h-[130px] text-[14.5px]"
                placeholder="Write the first post."
                onChange={(e) => draft.set(draft.title, e.target.value)}
            />
            <div className="mt-2 flex items-center gap-2.5">
                <Hint className="mt-0">{sizeLine(draft.text)}. The draft is kept on this device.</Hint>
                <span className="flex-1" />
                <Button variant="outline" onClick={close}>
                    Close
                </Button>
                <Button disabled={!ready || pending} onClick={() => void send()}>
                    {pending ? "Posting, waiting for a block…" : "Post topic"}
                </Button>
            </div>
        </Card>
    );
};

export const CommunityPage = () => {
    const here = useHere();
    const { plugin, user } = useForum();
    const [query] = useSearchParams();
    const { community, base } = here;
    const cat = Number(query.get("cat")) || 0;
    const shownCategory = cat ? here.category(cat) : undefined;
    const asked = query.get("tab");
    const tab: TabName = TABS.some(([name]) => name === asked) && !(cat && asked === "categories") ? (asked as TabName) : "latest";
    const [writing, setWriting] = useState(false);

    const version = useVersion("changed,local_changed", community.id);
    const list = useConnection((page) => plugin.call("topics", { community: community.id, category: cat, page }), {
        key: `topics:${community.id}:${cat}:${user}`,
        size: 30,
        version,
    });

    const topics = useMemo(() => {
        // Pinned topics first, as the community gives them; then the rest, each once.
        const pinned = here.view.pinned.filter((t) => !cat || t.category === cat);
        const seen = new Set(pinned.map((t) => t.id));
        const rest = list.nodes.filter((t) => !seen.has(t.id));
        const all = [...pinned, ...rest];
        if (tab === "new") return all.filter((t) => t.read === 0);
        if (tab === "unread") return all.filter((t) => unreadOf(t) > 0);
        if (tab === "top") return [...all].sort((a, b) => b.likes - a.likes || b.bumped - a.bumped);
        return all;
    }, [here.view.pinned, list.nodes, cat, tab]);

    const link = (name: TabName) => {
        const q = new URLSearchParams();
        if (cat) q.set("cat", String(cat));
        if (name !== "latest") q.set("tab", name);
        const text = q.toString();
        return text ? `${base}?${text}` : base;
    };
    const staffOnlyHere = !!shownCategory?.staff_only && !here.isStaff;

    return (
        <Page>
            <JoinBanner here={here} />
            {shownCategory && (
                <div className="mb-3 border-l-4 pl-3" style={{ borderLeftColor: `hsl(${shownCategory.hue} 60% 50%)` }}>
                    <h1 className="text-xl font-semibold">{shownCategory.name}</h1>
                    <div className="text-muted-foreground">{shownCategory.description}</div>
                </div>
            )}
            <div className="mb-2.5 flex flex-wrap items-center gap-0.5">
                {TABS.filter(([name]) => !(cat && name === "categories")).map(([name, label]) => (
                    <Tab key={name} to={link(name)} on={tab === name}>
                        {label}
                    </Tab>
                ))}
                <span className="flex-1" />
                {here.canPost && !writing && (
                    <Button size="lg" disabled={staffOnlyHere} title={staffOnlyHere ? "Only staff start topics here" : undefined} onClick={() => setWriting(true)}>
                        <Plus />
                        New topic
                    </Button>
                )}
            </div>
            {writing && here.canPost && <NewTopic category={cat} close={() => setWriting(false)} />}

            {tab === "categories" ? (
                <table className="w-full border-collapse" data-testid="categories">
                    <thead>
                        <tr>
                            <Th>Category</Th>
                            <Th className="text-center">Topics</Th>
                            <Th>Latest</Th>
                        </tr>
                    </thead>
                    <tbody>
                        {here.categories.map((c) => {
                            // The most recent of the topics read so far.
                            const latest = list.nodes.find((t) => t.category === c.id);
                            return (
                                <tr key={c.id} className="hover:[&>td]:bg-muted/45">
                                    <Td className="border-l-4" style={{ borderLeftColor: `hsl(${c.hue} 60% 50%)` }}>
                                        <Link to={`${base}?cat=${c.id}`}>
                                            <b className="text-[15.5px]">{c.name}</b>
                                        </Link>
                                        {c.staff_only && (
                                            <Pill className="ml-1.5">
                                                <Shield />
                                                staff start topics
                                            </Pill>
                                        )}
                                        <div className="text-muted-foreground text-[13px]">{c.description}</div>
                                    </Td>
                                    <Td className="text-center tabular-nums">{count(c.topics)}</Td>
                                    <Td>
                                        {latest ? (
                                            <>
                                                <Link to={`${base}/t/${latest.id}`} className="hover:text-link">
                                                    {latest.title}
                                                </Link>{" "}
                                                <span className="text-muted-foreground">· {ago(latest.bumped)}</span>
                                            </>
                                        ) : (
                                            <span className="text-muted-foreground">—</span>
                                        )}
                                    </Td>
                                </tr>
                            );
                        })}
                    </tbody>
                </table>
            ) : (
                <>
                    {topics.length > 0 && (
                        <table className="w-full border-collapse" data-testid="topics">
                            <thead>
                                <tr>
                                    <Th>Topic</Th>
                                    <Th className="hidden md:table-cell" />
                                    <Th className="text-center">Replies</Th>
                                    <Th className="hidden text-center md:table-cell">Likes</Th>
                                    <Th className="text-center">Activity</Th>
                                </tr>
                            </thead>
                            <tbody>
                                {topics.map((t) => (
                                    <TopicRow key={t.id} topic={t} base={base} category={here.category(t.category)} signedIn={!!user} />
                                ))}
                            </tbody>
                        </table>
                    )}
                    <ListFoot
                        listing={{ ...list, nodes: topics }}
                        empty={
                            !user && (tab === "new" || tab === "unread")
                                ? "Sign in to keep track of what you have read."
                                : tab === "unread"
                                  ? "Nothing here: you are caught up."
                                  : tab === "new" && list.hasMore
                                    ? "Nothing new among the topics read so far."
                                    : "Nothing here."
                        }
                    />
                </>
            )}
            {tab === "top" && (
                <Hint className="mt-3.5" data-testid="top-note">
                    Top sorts the topics shown here by likes: the ones this page has fetched so far, not every topic of the community.
                    “Show more” brings more of them in.
                </Hint>
            )}
            {tab !== "top" && tab !== "categories" && (
                <Hint className="mt-3.5">
                    New and Unread are worked out on this device from what you have opened, among the topics fetched so far; nothing is
                    written to the chain when you read.
                </Hint>
            )}
        </Page>
    );
};
