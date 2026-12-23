import { Pencil } from "lucide-react";
import { type FormEvent, type ReactNode, useState } from "react";

import { IssuerWords } from "@/components/issuer-words";

import { useArrange, useOwnName } from "@/hooks/use-token-list";
import { useTokenWords } from "@/hooks/use-token-words";
import { OWN_NAME_MAX } from "@/lib/token-list";

import { Button } from "@shared/shadcn/ui/button";

/**
 * THE NAME AT THE HEAD OF A TOKEN'S SCREEN: the person's own name for the
 * token where they gave it one, with the token's unique name always under
 * it (a name a person typed never stands for the token); else the unique
 * name. Beside it, the way to give the token a name of one's own, or
 * another, or none.
 *
 * The name is the wallet's client plugin's: kept by it on this device
 * (never in this page's own storage, never on the chain), answered live
 * (`ownNames`), and changed by one call (`name_token`). What is and is
 * not a name is the plugin's rule, said in its words where it refuses.
 */
export const TokenHeading = ({
    user,
    tokenId,
    unique,
    title,
    children,
}: {
    user: string;
    tokenId: number;
    /** The token's unique name, as text: what a screen reader is told is named. */
    unique: string;
    /** The unique name as the screen draws it. */
    title: ReactNode;
    /** What else stands beside the name (the ⓘ). */
    children?: ReactNode;
}) => {
    const own = useOwnName(user, tokenId).data ?? "";
    const words = useTokenWords(user, tokenId);
    const arrange = useArrange(user);
    const [typed, setTyped] = useState<string | undefined>(undefined);
    const [busy, setBusy] = useState(false);
    const [refused, setRefused] = useState("");
    const editing = typed !== undefined;

    const close = () => {
        setTyped(undefined);
        setRefused("");
    };
    const save = (event: FormEvent) => {
        event.preventDefault();
        if (typed === undefined || busy) return;
        setBusy(true);
        setRefused("");
        arrange
            .name(tokenId, typed.trim())
            .then(close, (error: unknown) =>
                setRefused(
                    error instanceof Error && error.message
                        ? error.message
                        : "That name could not be kept.",
                ),
            )
            .finally(() => setBusy(false));
    };

    return (
        <div className="min-w-0" data-testid="token-heading">
            <div className="flex flex-wrap items-center justify-center gap-x-1.5 text-lg font-semibold lg:justify-start">
                {own !== "" ? (
                    <span className="break-words" data-testid="token-own-name">
                        {own}
                    </span>
                ) : (
                    title
                )}
                {children}
                {!editing && (
                    <button
                        type="button"
                        data-testid="name-it"
                        onClick={() => setTyped(own)}
                        className="text-muted-foreground hover:text-foreground inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-xs font-medium"
                    >
                        <Pencil aria-hidden className="size-3" />
                        {own !== "" ? "Rename" : "Name it"}
                    </button>
                )}
            </div>
            {own !== "" && (
                <div className="text-muted-foreground break-all text-[13px]">
                    {title}
                </div>
            )}
            {/* What its issuer says of it: beside the unique name, never in its place. */}
            <IssuerWords
                displayName={words?.displayName ?? ""}
                description={words?.description ?? ""}
                className="mt-0.5 break-words text-[13.5px]"
            />
            {editing && (
                <form
                    onSubmit={save}
                    data-testid="own-name-form"
                    className="mt-2 flex flex-wrap items-center justify-center gap-2 lg:justify-start"
                >
                    <input
                        // (Opened by the person's own press: the field is what they came for.)
                        autoFocus
                        value={typed}
                        maxLength={OWN_NAME_MAX}
                        placeholder="Your name for it"
                        aria-label={`Your name for ${unique}`}
                        autoComplete="off"
                        onChange={(event) => setTyped(event.target.value)}
                        onKeyDown={(event) => {
                            if (event.key === "Escape") close();
                        }}
                        className="bg-background focus-visible:ring-ring min-w-0 max-w-[16rem] flex-1 rounded-xl border px-3 py-1.5 text-sm font-normal focus-visible:outline-none focus-visible:ring-2"
                    />
                    <Button type="submit" size="sm" className="rounded-xl" disabled={busy}>
                        Save
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        variant="ghost"
                        className="rounded-xl"
                        onClick={close}
                    >
                        Cancel
                    </Button>
                    {refused !== "" && (
                        <p
                            role="alert"
                            className="text-destructive basis-full text-xs font-normal"
                            data-testid="own-name-refused"
                        >
                            {refused}
                        </p>
                    )}
                    <small className="text-muted-foreground basis-full text-xs font-normal">
                        Kept on this device only. Leave it empty to use the token&apos;s
                        own name.
                    </small>
                </form>
            )}
        </div>
    );
};
