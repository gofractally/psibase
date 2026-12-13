// The plugin played at its API, with a little mail in it: for drawing the page without a browser's supervisor
// (the layout pictures of ../../harness, in the browsers that cannot sign in under automation).
import type { ClientPluginState } from "@psibase/common-lib";

import type { Compose, Folder, MailPlugin, MessageView, Methods, Settings, ThreadLine } from "@/plugin";

const hex = (n: number) => n.toString(16).padStart(32, "0");
const NOW = new Date(2026, 11, 12, 15, 30).getTime();
const H = 3_600_000;

type Kept = MessageView & { thread: string };
const message = (n: number, thread: number, from: string, name: string, subject: string, body: string, ago: number, more: Partial<MessageView> = {}): Kept => ({
    id: hex(n),
    thread: hex(thread),
    from,
    from_name: name,
    from_avatar: "",
    to: from === "dana" ? ["alice"] : ["dana"],
    cc: [],
    bcc: [],
    subject,
    body,
    body_text: body,
    sent_ms: NOW - ago * H,
    expires_s: Math.round((NOW + 30 * 24 * H) / 1000),
    delete_s: 0,
    attachments: [],
    mine: from === "dana",
    read: true,
    starred: false,
    place: "inbox",
    labels: [],
    state: from === "dana" ? "sent" : "received",
    note: "",
    direct: false,
    draft: false,
    ...more,
});

export const sample = (): Kept[] => [
    message(1, 1, "alice", "Alice Liddell", "Lunch on Friday", "Are you free at noon?\nThe usual place.", 30),
    message(2, 1, "dana", "", "Re: Lunch on Friday", "Yes, noon works.\n\nOn 11 Dec 2026, 09:30 UTC, alice wrote:\n> Are you free at noon?\n> The usual place.", 26),
    message(3, 1, "alice", "Alice Liddell", "Re: Lunch on Friday", "Wonderful. I will book the table by the window, the one with the view over the river.\n\n> Yes, noon works.", 2, { read: false }),
    message(4, 4, "bob", "Bob Marsh", "Quarterly numbers", "Revenue is up **eleven percent** on the quarter. The full sheet is attached; the short version:\n\n| Quarter | Revenue |\n| --- | --- |\n| Q3 | 4.1 |\n| Q4 | **4.6** |\n\n- costs are *flat*\n- two hires, ~~three~~ as planned\n\nMore in [the board notes](https://example.org/board/q4).\n\n> Can you send the numbers before Friday?", 5, { read: false, starred: true, labels: ["Work"], attachments: [{ index: 0, name: "q4-numbers.pdf", mime: "application/pdf", size: 482_133 }] }),
    message(5, 5, "carol", "", "Trip photos", "The mountain was wonderful. I put the best ones together for you.", 50, { labels: ["Travel"] }),
    message(6, 6, "dana", "", "Are you there", "I wanted to ask about the flat.", 3, { to: ["erin"], state: "waiting", note: "Waiting for erin: they have not set up their keys yet. They were told you want to write." }),
    message(7, 7, "shop", "The Corner Shop", "Your order has shipped and is on its way to you with the afternoon courier", "It should reach you tomorrow before noon. You can follow it with the number below.", 200),
    message(8, 8, "frank", "", "", "(no subject, a short line)", 400, { read: false }),
];

export const fakePlugin = (user = "dana", keys: "ready" | "no-roots" | "other-passkey" = "ready"): MailPlugin => {
    const all = sample();
    const drafts: Compose[] = [{ draft: hex(99), to: ["alice"], cc: [], bcc: [], subject: "Half a thought", body: "I was going to say", in_reply_to: "", ttl_s: 0, attachments: [] }];
    let roomGiven = false;
    let settings: Settings = { signature: "Dana", ttl_s: 30 * 86400, read_timer_s: 0, keep_network: true, copy_host: false, keep_device: true, sync_devices: true, notify: "inbox", hide_length: true };
    const heard = new Map<string, Set<(args: never) => void>>();
    const changed = () => heard.get("changed")?.forEach((handler) => (handler as (args: { thread: string }) => void)({ thread: "" }));
    const inFolder = (folder: string, m: Kept) =>
        folder === "inbox" ? !m.mine && m.place === "inbox" : folder === "starred" ? m.starred : folder === "sent" ? m.mine : folder === "all" ? m.place !== "trash" && m.place !== "spam" : folder === "spam" || folder === "trash" ? m.place === folder : folder.startsWith("label:") ? m.labels.includes(folder.slice(6)) : false;
    const lines = (folder: string, query: string): ThreadLine[] => {
        if (folder === "drafts") return drafts.map((d) => ({ thread: d.draft, subject: d.subject, snippet: d.body, people: ["me"], face: "", face_avatar: "", count: 0, unread: false, starred: false, attachments: false, labels: [], last_ms: NOW - H, draft: true, trouble: false }));
        const words = query.toLowerCase().split(/\s+/).filter(Boolean);
        const roots = new Set(all.filter((m) => inFolder(folder, m) && words.every((w) => `${m.from} ${m.from_name} ${m.subject} ${m.body}`.toLowerCase().includes(w))).map((m) => m.thread));
        return [...roots]
            .map((root) => {
                const of = all.filter((m) => m.thread === root).sort((a, b) => Number(a.sent_ms) - Number(b.sent_ms));
                const latest = of[of.length - 1];
                const theirs = [...of].reverse().find((m) => !m.mine);
                return {
                    thread: root,
                    subject: of[0].subject,
                    snippet: latest.body.split("\n").filter((l) => !l.startsWith(">")).join(" ").slice(0, 140),
                    people: [...new Set(of.map((m) => (m.mine ? "me" : m.from_name || m.from)))],
                    face: theirs?.from ?? "",
                    face_avatar: "",
                    count: of.length,
                    unread: of.some((m) => !m.read && !m.mine),
                    starred: of.some((m) => m.starred),
                    attachments: of.some((m) => m.attachments.length > 0),
                    labels: [...new Set(of.flatMap((m) => m.labels))],
                    last_ms: latest.sent_ms,
                    draft: false,
                    trouble: of.some((m) => m.state === "waiting" || m.state === "failed"),
                };
            })
            .sort((a, b) => Number(b.last_ms) - Number(a.last_ms));
    };
    const folders = (): Folder[] =>
        [
            ["inbox", "Inbox"],
            ["starred", "Starred"],
            ["sent", "Sent"],
            ["drafts", "Drafts"],
            ["all", "All mail"],
            ["spam", "Spam"],
            ["trash", "Trash"],
            ["label:Travel", "Travel"],
            ["label:Work", "Work"],
        ].map(([id, name]) => {
            const of = lines(id, "");
            return { id, name, label: id.startsWith("label:"), hue: id === "label:Work" ? 210 : 140, total: of.length, unread: id === "drafts" ? of.length : of.filter((l) => l.unread).length };
        });
    const status = () => ({ user, open: keys === "ready", keys, device: hex(7), unread: lines("inbox", "").filter((l) => l.unread).length, waiting: 1, introducer: "none", devices: 0, synced_ms: NOW });
    const of = (ids: string[], threads: boolean) => all.filter((m) => ids.includes(threads ? m.thread : m.id));
    const methods: { [K in keyof Methods]?: (args: Methods[K]["args"]) => Methods[K]["result"] } = {
        status,
        open: status,
        sync: () => 0,
        channels: () => [],
        expect: () => null,
        folders,
        threads: ({ folder, query }) => ({ edges: lines(folder, query).map((node, n) => ({ node, cursor: String(n) })), pageInfo: { hasNextPage: false, hasPreviousPage: false, startCursor: "", endCursor: "" } }),
        thread: ({ thread }) => {
            const messages = all.filter((m) => m.thread === thread).sort((a, b) => Number(a.sent_ms) - Number(b.sent_ms));
            return { thread, subject: messages[0]?.subject ?? "", labels: [...new Set(messages.flatMap((m) => m.labels))], messages };
        },
        mark: ({ ids, what, threads }) => {
            for (const m of of(ids, threads)) {
                if (what === "read") m.read = true;
                if (what === "unread") m.read = false;
                if (what === "star") m.starred = true;
                if (what === "unstar") m.starred = false;
                if (what === "archive" || what === "trash" || what === "spam") m.place = what;
                if (what === "inbox" || what === "not-spam") m.place = "inbox";
            }
            changed();
            return null;
        },
        label: ({ ids, label, on, threads }) => {
            for (const m of of(ids, threads)) m.labels = on ? [...new Set([...m.labels, label])] : m.labels.filter((l) => l !== label);
            changed();
            return null;
        },
        draft: ({ id }) => drafts.find((d) => d.draft === id) ?? drafts[0],
        save_draft: ({ message: m }) => m.draft || hex(100),
        discard_draft: () => null,
        answer: ({ id, how }) => {
            const parent = all.find((m) => m.id === id)!;
            return { draft: "", to: how === "forward" ? [] : [parent.from], cc: [], bcc: [], subject: `${how === "forward" ? "Fwd" : "Re"}: ${parent.subject.replace(/^Re: /, "")}`, body: `\n\nOn 12 Dec 2026, 13:30 UTC, ${parent.from} wrote:\n${parent.body.split("\n").map((l) => `> ${l}`).join("\n")}\n`, in_reply_to: how === "forward" ? "" : id, ttl_s: 0, attachments: [] };
        },
        send: () => ({ id: hex(50), thread: hex(50), state: "sent", note: "", refused: [], waiting: [], transactions: 1 }),
        people: ({ filter }) =>
            [
                { account: "alice", nickname: "", name: "Alice Liddell", avatar: "", state: "ready" as const, me: false },
                { account: "bob", nickname: "", name: "Bob Marsh", avatar: "", state: "ready" as const, me: false },
                { account: "erin", nickname: "", name: "", avatar: "", state: "no-keys" as const, me: false },
            ].filter((p) => `${p.account} ${p.name}`.toLowerCase().includes(filter.toLowerCase())),
        people_in_contacts: () => [],
        knocks: () => [],
        rules: () => [{ n: 1, field: "subject", contains: "invoice", action: "label", label: "Work" }],
        // The first file is refused for want of room in Files (as the plugin says it), the next goes through.
        attach: ({ name, mime, bytes }) => {
            if (!roomGiven) {
                roomGiven = true;
                throw new Error(`plugin: files-full: ChainMail needs 2.1 MB more of your Files to keep “${name}”. Give it more space in Files, then try again.`);
            }
            return { name, mime, size: bytes.length / 2, token: "00" };
        },
        settings: () => settings,
        space: () => ({ granted: true, quota: 16 * 1024 * 1024, used: 5 * 1024 * 1024 }),
        set_settings: ({ settings: next }) => ((settings = next), null),
        settings_note: () => "",
        retry: () => null,
        empty: () => 0,
    };
    const state: ClientPluginState = { status: "live", user, session: 1 } as ClientPluginState;
    return {
        call: (method, args) => {
            const made = methods[method] as ((args: unknown) => unknown) | undefined;
            return made ? Promise.resolve(made(args) as never) : Promise.reject(new Error(`the played plugin has no ${method}`));
        },
        on: (event, handler) => {
            if (!heard.has(event)) heard.set(event, new Set());
            heard.get(event)!.add(handler as (args: never) => void);
            return () => void heard.get(event)!.delete(handler as (args: never) => void);
        },
        state: () => state,
        onState: (handler) => (handler(state), () => undefined),
        onSession: () => () => undefined,
    };
};
