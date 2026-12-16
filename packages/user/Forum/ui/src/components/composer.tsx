// Writing: the draft the plugin keeps on the device, and the one way an
// account gets into a post as a mention (the writer picks a member; the
// post then carries the name, and only such names are drawn as accounts).
import { AtSign, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import { Account } from "@/components/account";
import { useForum } from "@/hooks/use-forum";
import { MENTION_WORDS, quietProps } from "@/lib/quiet";
import { ROLE, why } from "@/plugin";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";

export const MAX_MENTIONS = 8;

const bytes = (text: string) => new TextEncoder().encode(text).length;
export const sizeLine = (text: string) =>
    text ? `${bytes(text).toLocaleString("en-US")} bytes of text, compressed before it is sent` : "Markdown works: **bold**, *italic*, `code`, > quote, - lists";

/**
 * The draft of a reply (`topic`) or of a new topic (topic 0): read once
 * from the plugin, and saved through it a moment after each change. What
 * the user is typing is theirs: a draft read late does not replace it.
 */
export const useDraft = (community: number, topic: number, enabled: boolean) => {
    const { plugin } = useForum();
    const [title, setTitle] = useState("");
    const [text, setText] = useState("");
    const touched = useRef(false);
    const waiting = useRef<{ timer: number; title: string; text: string } | null>(null);

    const send = useCallback(
        (title: string, text: string) => void plugin.call("save_draft", { community, topic, title, text }).catch(() => undefined),
        [plugin, community, topic],
    );
    const flush = useCallback(() => {
        const w = waiting.current;
        if (!w) return;
        window.clearTimeout(w.timer);
        waiting.current = null;
        send(w.title, w.text);
    }, [send]);

    useEffect(() => {
        if (!enabled) return;
        let wanted = true;
        touched.current = false;
        plugin.call("draft", { community, topic }).then(
            ([savedTitle, savedText]) => {
                if (!wanted || touched.current) return;
                setTitle(savedTitle);
                setText(savedText);
            },
            () => undefined,
        );
        return () => {
            wanted = false;
            flush();
        };
    }, [plugin, community, topic, enabled, flush]);

    const set = useCallback(
        (nextTitle: string, nextText: string) => {
            touched.current = true;
            setTitle(nextTitle);
            setText(nextText);
            if (waiting.current) window.clearTimeout(waiting.current.timer);
            waiting.current = { timer: window.setTimeout(flush, 1200), title: nextTitle, text: nextText };
        },
        [flush],
    );
    /** Sent: nothing is left to keep. */
    const clear = useCallback(() => {
        if (waiting.current) window.clearTimeout(waiting.current.timer);
        waiting.current = null;
        touched.current = true;
        setTitle("");
        setText("");
        send("", "");
    }, [send]);
    return { title, text, set, clear };
};

/** The mentions a text still carries: those picked whose `@name` is still in it. */
export const mentionsIn = (text: string, picked: string[]) => picked.filter((name) => text.includes(`@${name}`)).slice(0, MAX_MENTIONS);

/**
 * Picking a member to mention: the name is checked with the plugin (it must
 * be a member here), and `onPick` then puts `@name` into the text.
 */
export const MentionPicker = ({
    community,
    picked,
    onPick,
    onDrop,
}: {
    community: number;
    picked: string[];
    onPick: (account: string) => void;
    onDrop: (account: string) => void;
}) => {
    const { plugin } = useForum();
    const [name, setName] = useState("");
    const [said, setSaid] = useState("");
    const [asking, setAsking] = useState(false);
    const pick = async () => {
        const account = name.trim().replace(/^@/, "");
        if (!account) return;
        if (picked.includes(account)) return setSaid("Already mentioned.");
        if (picked.length >= MAX_MENTIONS) return setSaid(`A post mentions at most ${MAX_MENTIONS} members.`);
        setAsking(true);
        try {
            const member = await plugin.call("member", { community, account });
            if (!member || member.role === ROLE.left) return setSaid("Not a member of this community.");
            // The name as the plugin gave it back, not as it was typed.
            onPick(member.account);
            setName("");
            setSaid("");
        } catch (failure) {
            setSaid(why(failure));
        } finally {
            setAsking(false);
        }
    };
    return (
        <div className="flex flex-wrap items-center gap-2">
            <Input
                value={name}
                className="h-7 w-[170px] text-[12.5px]"
                onChange={(e) => {
                    setName(e.target.value);
                    setSaid("");
                }}
                onKeyDown={(e) => {
                    if (e.key === "Enter") {
                        e.preventDefault();
                        void pick();
                    }
                }}
                {...quietProps(MENTION_WORDS)}
            />
            <Button type="button" size="sm" variant="outline" disabled={asking || !name.trim()} onClick={() => void pick()}>
                <AtSign />
                Mention
            </Button>
            {picked.map((account) => (
                <span key={account} className="inline-flex items-center gap-1 rounded-full border px-2 py-px">
                    <Account name={account} />
                    <button type="button" aria-label={`Remove the mention of @${account}`} onClick={() => onDrop(account)}>
                        <X className="size-3" />
                    </button>
                </span>
            ))}
            {said && <span className="text-muted-foreground text-[12.5px]">{said}</span>}
        </div>
    );
};
