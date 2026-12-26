import { useState } from "react";

import { LOOK_AT_WORDS, leaveField, quietProps } from "@/lib/quiet";

import { Button } from "@shared/shadcn/ui/button";

/** `/`, nobody signed in: sign in, or look at an account's files. */
export const Landing = ({
    onSignIn,
    onOpen,
}: {
    onSignIn?: () => void;
    onOpen?: (account: string) => void;
}) => {
    const [name, setName] = useState("");
    return (
        <div className="bg-card mx-auto mt-10 w-full max-w-md space-y-5 rounded-xl border p-6" data-testid="landing">
            <h2 className="text-lg font-semibold">Browse files</h2>
            <p className="text-muted-foreground text-sm">Keep files and a website on the network.</p>
            <p className="flex items-center gap-3 text-sm">
                <Button onClick={onSignIn} data-testid="sign-in">Sign in</Button>
                to see your files.
            </p>
            <form
                className="space-y-2 text-sm"
                onSubmit={(event) => {
                    event.preventDefault();
                    if (!name.trim()) return;
                    // (The field is left before the account's files take this page's place.)
                    leaveField();
                    onOpen?.(name.trim().toLowerCase());
                }}
            >
                <label htmlFor="look-at" className="text-muted-foreground block">
                    Or look at an account&apos;s files:
                </label>
                <span className="flex gap-2">
                    <input
                        value={name}
                        onChange={(event) => setName(event.target.value)}
                        className="border-input bg-background min-w-0 flex-1 rounded-md border px-3 py-1.5"
                        {...quietProps(LOOK_AT_WORDS)}
                    />
                    <Button type="submit" variant="outline">Open</Button>
                </span>
            </form>
        </div>
    );
};

/** Nothing is there. */
export const NothingThere = ({
    account,
    mine,
    folder,
    onTop,
}: {
    account: string;
    mine: boolean;
    /** The name that is not there (a folder or a file); none: the account has no files at all. */
    folder?: string;
    onTop?: () => void;
}) => (
    <div className="bg-card mx-auto mt-10 w-full max-w-md space-y-4 rounded-xl border p-6 text-sm" data-testid="nothing-there">
        <p>
            {folder
                ? `${mine ? "You have" : `${account} has`} nothing named "${folder}" here.`
                : `${account} has no files.`}
        </p>
        {folder && (
            <Button variant="outline" onClick={onTop}>
                Go to {mine ? "your" : `${account}'s`} files
            </Button>
        )}
    </div>
);
