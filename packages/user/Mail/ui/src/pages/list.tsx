// A FOLDER'S LIST: one line a thread (who, subject, the beginning of the latest message, when), unread in bold,
// a star, a box to choose it, and what can be done to everything chosen.
import { Archive, Inbox, MailOpen, Mail as MailIcon, Menu, OctagonAlert, Paperclip, RefreshCw, Star, Tag, Trash2 } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import { Face } from "@/components/face";
import { SearchField, Tick } from "@/components/fields";
import { listTime } from "@/lib/format";
import { type ThreadLine, first, ms } from "@/plugin";
import { useMail } from "@/use-mail";

const PAGE = 50;

const EMPTY: Record<string, string> = {
    inbox: "Nothing new. Mail sent to you shows up here.",
    starred: "Nothing starred. Star a message to find it again quickly.",
    sent: "Nothing sent yet.",
    drafts: "No drafts. A message you start and do not send is kept here.",
    all: "No mail yet.",
    spam: "No spam.",
    trash: "The trash is empty.",
};

export const Line = ({ line, chosen, on, onChoose, onStar, onOpen }: { line: ThreadLine; chosen: boolean; on: boolean; onChoose: () => void; onStar: () => void; onOpen: () => void }) => (
    <li className={`line${line.unread ? " unread" : ""}${chosen ? " chosen" : ""}${on ? " on" : ""}`} data-thread={line.thread}>
        <Tick words={`Choose “${line.subject || "no subject"}”`} checked={chosen} onChange={onChoose} />
        <button type="button" className={`star${line.starred ? " lit" : ""}`} aria-label={line.starred ? "Remove the star" : "Star"} aria-pressed={line.starred} onClick={onStar}>
            <Star size={18} fill={line.starred ? "currentColor" : "none"} />
        </button>
        <button type="button" className="open" onClick={onOpen}>
            <Face account={line.face || line.people[0] || "?"} avatar={line.face_avatar} size={36} />
            <span className="who">
                {line.draft && line.count === 0 ? <em className="draft">Draft</em> : line.people.join(", ")}
                {line.count > 1 && <small> {line.count}</small>}
                {line.draft && line.count > 0 && <em className="draft"> · Draft</em>}
            </span>
            <span className="what">
                <span className="subject">{line.subject || "(no subject)"}</span>
                <span className="snippet">{line.snippet && ` – ${line.snippet}`}</span>
            </span>
            <span className="marks">
                {line.labels.map((label) => (
                    <i key={label} className="label">
                        {label}
                    </i>
                ))}
                {line.trouble && <OctagonAlert size={15} className="trouble" aria-label="Not delivered to everybody yet" />}
                {line.attachments && <Paperclip size={15} aria-label="Has a file" />}
            </span>
            <time>{listTime(ms(line.last_ms))}</time>
        </button>
    </li>
);

/** Whether a key press is the person typing somewhere: no shortcut acts then. */
export const typing = (event: KeyboardEvent): boolean => {
    const target = event.target as HTMLElement | null;
    return event.metaKey || event.ctrlKey || event.altKey || !!target?.closest("input, textarea, select, [contenteditable]");
};

export const List = ({ onMenu }: { onMenu: () => void }) => {
    const [lines, setLines] = useState<ThreadLine[]>([]);
    const [cursor, setCursor] = useState(-1);
    const search = useRef<HTMLInputElement>(null);
    const { plugin, route, go, folders, version, run, say } = useMail();
    const folder = route.at === "list" ? route.folder : "inbox";
    const query = route.at === "list" ? route.query : "";
    const [typed, setTyped] = useState(query);
    const [more, setMore] = useState(false);
    const [shown, setShown] = useState(PAGE);
    const [chosen, setChosen] = useState<Set<string>>(new Set());
    const [loaded, setLoaded] = useState(false);
    const [labelling, setLabelling] = useState(false);
    const [busy, setBusy] = useState(false);
    const asked = useRef(0);

    useEffect(() => setTyped(query), [query]);
    useEffect(() => {
        setChosen(new Set());
        setShown(PAGE);
    }, [folder, query]);
    useEffect(() => {
        const mine = ++asked.current;
        void plugin.call("threads", { folder, query, page: first(shown) }).then(
            (page) => {
                if (mine !== asked.current) return;
                setLines(page.edges.map((edge) => edge.node));
                setMore(page.pageInfo.hasNextPage);
                setLoaded(true);
            },
            () => undefined,
        );
    }, [plugin, folder, query, shown, version]);

    const ids = chosen.size ? lines.filter((line) => chosen.has(line.thread)).map((line) => line.thread) : [];
    const mark = useCallback((what: string, threads: string[], done?: string) => void run(plugin.call("mark", { ids: threads, what, threads: true }), done).then(() => setChosen(new Set())), [plugin, run]);
    const open = (line: ThreadLine) => (line.draft && line.count === 0 ? go({ at: "compose", draft: line.thread, reply: "", how: "reply", folder, to: "" }) : go({ at: "thread", thread: line.thread, folder, query }));
    const here = folders.find((f) => f.id === folder);
    const title = query ? `Results for “${query}”` : (here?.name ?? folder.replace(/^label:/, ""));
    const allChosen = lines.length > 0 && lines.every((line) => chosen.has(line.thread));
    const anyUnread = lines.some((line) => chosen.has(line.thread) && line.unread);
    const refresh = () => {
        setBusy(true);
        void run(plugin.call("sync", {})).then(() => setBusy(false));
    };

    // THE KEYS (as a mail program has them): j/k down and up, o or Enter open, x choose, s star, e archive,
    // # to the trash, ! spam, Shift+I read, Shift+U unread, / search.
    const keys = useRef<(event: KeyboardEvent) => void>(() => undefined);
    keys.current = (event) => {
        if (typing(event)) return;
        const line = lines[cursor];
        const act = ids.length ? ids : line ? [line.thread] : [];
        const did = () => event.preventDefault();
        if (event.key === "j") return did(), setCursor(Math.min(lines.length - 1, cursor + 1));
        if (event.key === "k") return did(), setCursor(Math.max(0, cursor - 1));
        if (event.key === "/") return did(), search.current?.focus();
        if (!line && !ids.length) return;
        if ((event.key === "o" || event.key === "Enter") && line) return did(), open(line);
        if (event.key === "x" && line) {
            const next = new Set(chosen);
            if (!next.delete(line.thread)) next.add(line.thread);
            return did(), setChosen(next);
        }
        if (event.key === "s" && line) return did(), void run(plugin.call("mark", { ids: [line.thread], what: line.starred ? "unstar" : "star", threads: true }));
        if (event.key === "e") return did(), mark("archive", act, "Archived");
        if (event.key === "#") return did(), mark("trash", act, "Moved to the trash");
        if (event.key === "!") return did(), mark("spam", act, "Marked as spam");
        if (event.key === "I") return did(), mark("read", act);
        if (event.key === "U") return did(), mark("unread", act);
    };
    useEffect(() => {
        const heard = (event: KeyboardEvent) => keys.current(event);
        window.addEventListener("keydown", heard);
        return () => window.removeEventListener("keydown", heard);
    }, []);
    useEffect(() => {
        document.querySelector(".line.on")?.scrollIntoView({ block: "nearest" });
    }, [cursor]);

    return (
        <section className="list" aria-label={title}>
            <header className="bar">
                <button type="button" className="icon menu" aria-label="Folders" onClick={onMenu}>
                    <Menu size={22} />
                </button>
                <SearchField
                    ref={search}
                    words="Search mail"
                    value={typed}
                    onChange={(event) => setTyped(event.target.value)}
                    onKeyDown={(event) => {
                        if (event.key === "Enter") go({ at: "list", folder, query: typed.trim() });
                        if (event.key === "Escape") {
                            setTyped("");
                            go({ at: "list", folder, query: "" });
                            event.currentTarget.blur();
                        }
                    }}
                />
            </header>
            <div className="tools" role="toolbar" aria-label="What to do with the chosen mail">
                <Tick words={allChosen ? "Choose none" : "Choose all"} checked={allChosen} onChange={() => setChosen(allChosen ? new Set() : new Set(lines.map((line) => line.thread)))} />
                {ids.length === 0 ? (
                    <>
                        <h1>{title}</h1>
                        {(folder === "trash" || folder === "spam") && lines.length > 0 && !query && (
                            <button type="button" className="quiet" onClick={() => void run(plugin.call("empty", { folder }).then((n) => say(`${n} deleted for good`)))}>
                                Empty {folder === "trash" ? "the trash" : "spam"} now
                            </button>
                        )}
                        <span className="grow" />
                        <button type="button" className="icon" aria-label="Check for new mail" onClick={refresh} disabled={busy}>
                            <RefreshCw size={18} className={busy ? "spin" : ""} />
                        </button>
                    </>
                ) : (
                    <>
                        <b className="count">{ids.length} chosen</b>
                        {folder === "trash" || folder === "spam" ? (
                            <>
                                <button type="button" className="icon" title={folder === "spam" ? "Not spam" : "Move back"} aria-label={folder === "spam" ? "Not spam" : "Move back"} onClick={() => mark(folder === "spam" ? "not-spam" : "inbox", ids, "Moved back")}>
                                    <Inbox size={18} />
                                </button>
                                <button type="button" className="icon" title="Delete for good" aria-label="Delete for good" onClick={() => mark("delete", ids, "Deleted for good")}>
                                    <Trash2 size={18} />
                                </button>
                            </>
                        ) : (
                            <>
                                <button type="button" className="icon" title="Archive" aria-label="Archive" onClick={() => mark("archive", ids, "Archived")}>
                                    <Archive size={18} />
                                </button>
                                <button type="button" className="icon" title="Move to the trash" aria-label="Move to the trash" onClick={() => mark("trash", ids, "Moved to the trash")}>
                                    <Trash2 size={18} />
                                </button>
                                <button type="button" className="icon" title="Spam" aria-label="Spam" onClick={() => mark("spam", ids, "Marked as spam")}>
                                    <OctagonAlert size={18} />
                                </button>
                            </>
                        )}
                        <button type="button" className="icon" title={anyUnread ? "Mark as read" : "Mark as unread"} aria-label={anyUnread ? "Mark as read" : "Mark as unread"} onClick={() => mark(anyUnread ? "read" : "unread", ids)}>
                            {anyUnread ? <MailOpen size={18} /> : <MailIcon size={18} />}
                        </button>
                        <span className="pop">
                            <button type="button" className="icon" title="Label" aria-label="Label" aria-expanded={labelling} onClick={() => setLabelling(!labelling)}>
                                <Tag size={18} />
                            </button>
                            {labelling && (
                                <ul className="menu-list" role="menu">
                                    {folders.filter((f) => f.label).length === 0 && <li className="none">No labels yet: make one in the list of folders.</li>}
                                    {folders
                                        .filter((f) => f.label)
                                        .map((f) => (
                                            <li key={f.id}>
                                                <button type="button" role="menuitem" onClick={() => (setLabelling(false), void run(plugin.call("label", { ids, label: f.name, on: true, threads: true }), `Labelled ${f.name}`).then(() => setChosen(new Set())))}>
                                                    {f.name}
                                                </button>
                                            </li>
                                        ))}
                                </ul>
                            )}
                        </span>
                    </>
                )}
            </div>
            {loaded && lines.length === 0 ? (
                <p className="empty">{query ? "Nothing matches. Try fewer words, or from:someone, has:attachment, label:work, before:2026-12-01, is:unread." : (EMPTY[folder] ?? "Nothing has this label.")}</p>
            ) : (
                <ul className="lines">
                    {lines.map((line, n) => (
                        <Line
                            key={line.thread}
                            line={line}
                            on={n === cursor}
                            chosen={chosen.has(line.thread)}
                            onChoose={() => {
                                const next = new Set(chosen);
                                if (!next.delete(line.thread)) next.add(line.thread);
                                setChosen(next);
                                setCursor(n);
                            }}
                            onStar={() => void run(plugin.call("mark", { ids: [line.thread], what: line.starred ? "unstar" : "star", threads: true }))}
                            onOpen={() => open(line)}
                        />
                    ))}
                </ul>
            )}
            {more && (
                <button type="button" className="quiet older" onClick={() => setShown(shown + PAGE)}>
                    Show older mail
                </button>
            )}
        </section>
    );
};
