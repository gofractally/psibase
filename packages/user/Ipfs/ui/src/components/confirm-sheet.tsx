import { type ReactNode, useCallback, useRef, useState } from "react";

import type { Confirm, Question } from "@/lib/host-files";

import { sizeOf } from "@/lib/words";

/** The question's words: its title (the file is named in it), what happens, and the word on the button that does it. */
export const confirmWords = (q: Question, host?: string): { title: string; lines: string[]; yes: string; harm: boolean } => {
    switch (q.kind) {
        case "replace":
            return {
                title: `Replace ${q.path}?`,
                lines: [
                    `The file kept at ${q.domain} (${sizeOf(q.size)}) is replaced by the one you chose (${sizeOf(q.newer)}).`,
                    "The file there now is gone for good. This cannot be undone.",
                    "Whoever you shared it with reads the new one.",
                ],
                yes: "Replace",
                harm: true,
            };
        case "remove":
            return {
                title: `Delete ${q.path}?`,
                lines: [`It is no longer kept at ${q.domain} (${sizeOf(q.size)}).`, "If it is kept nowhere else, it is gone for good. This cannot be undone."],
                yes: "Delete",
                harm: true,
            };
        case "public": {
            const many = q.files !== undefined;
            return {
                title: many ? `Make ${q.files === 1 ? "the file" : `the ${q.files} files`} in ${q.path} public?` : `Make ${q.path} public?`,
                lines: [
                    `Anyone can then read ${many ? "them" : "it"} at ${q.domain}, signed in or not (${sizeOf(q.size)}).`,
                    `You pay ${host ? `@${host}` : "the host"} for the reads by people who are not signed in, for as long as ${many ? "they stay" : "it stays"} public.`,
                    many ? `Files you put into ${q.path} later are public too.` : "You can take this back at any time.",
                ],
                yes: "Make public",
                harm: false,
            };
        }
    }
};

export interface ConfirmSheetProps {
    question: Question;
    /** The host's account, for "you pay @host". */
    host?: string;
    /** The person's answer. Closing the sheet is `false`. */
    onAnswer: (yes: boolean) => void;
}

/**
 * THE PAGE'S OWN CONFIRM (lib/host-files.ts): the one thing between a
 * press and a file replaced, deleted or made public. The file is named in
 * the title; "Cancel" has the focus; only the second button says yes.
 */
export const ConfirmSheet = ({ question, host, onAnswer }: ConfirmSheetProps) => {
    const words = confirmWords(question, host);
    return (
        <div
            role="alertdialog"
            aria-modal="true"
            aria-labelledby="confirm-title"
            data-testid="confirm-sheet"
            className="fixed inset-0 z-50 grid place-items-end bg-black/50 sm:place-items-center"
            onClick={(e) => e.target === e.currentTarget && onAnswer(false)}
            onKeyDown={(e) => e.key === "Escape" && onAnswer(false)}
        >
            <div className="bg-background w-full max-w-lg space-y-3 rounded-t-xl border p-5 sm:rounded-xl">
                <h2 id="confirm-title" className="text-lg font-semibold break-words">{words.title}</h2>
                {words.lines.map((line) => (
                    <p key={line} className="text-muted-foreground text-sm">{line}</p>
                ))}
                <div className="flex justify-end gap-2 pt-2">
                    <button type="button" autoFocus data-testid="confirm-no" className="rounded-full border px-4 py-2" onClick={() => onAnswer(false)}>
                        Cancel
                    </button>
                    <button
                        type="button"
                        data-testid="confirm-yes"
                        className={`rounded-full px-4 py-2 font-semibold ${words.harm ? "bg-destructive text-white" : "bg-primary text-primary-foreground"}`}
                        onClick={() => onAnswer(true)}
                    >
                        {words.yes}
                    </button>
                </div>
            </div>
        </div>
    );
};

/**
 * The page's `Confirm` (lib/host-files.ts) and the sheet to draw: one
 * question at a time; a second one while the first is up is answered no
 * at once, and so is one still up when its answer can no longer be given.
 */
export const useConfirm = (host?: string): [Confirm, ReactNode] => {
    const [question, setQuestion] = useState<Question>();
    const answer = useRef<(yes: boolean) => void>(undefined);
    const confirm = useCallback<Confirm>((asked) => {
        if (answer.current) return Promise.resolve(false);
        return new Promise<boolean>((resolve) => {
            answer.current = resolve;
            setQuestion(asked);
        });
    }, []);
    const onAnswer = useCallback((yes: boolean) => {
        const resolve = answer.current;
        answer.current = undefined;
        setQuestion(undefined);
        resolve?.(yes);
    }, []);
    return [confirm, question ? <ConfirmSheet question={question} host={host} onAnswer={onAnswer} /> : null];
};
