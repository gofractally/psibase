// THE SCREENS OF AN ADMIN WHOSE WAY IN IS A SECRET KEY
// (gofractally/psibase#3019): for someone who has no passkey. A 32-byte
// key, written as one line of text, stands where the passkey stands; the
// node keeps no copy of it, and the person keeps it in a password manager.
//
//   OtherOptionsScreen   reached ONLY by the link "Other options" under
//                        the button of the passkey's set-up screen
//                        (screens.tsx, gate.tsx): the one-time password,
//                        and a key that the page makes or the person
//                        gives. A made key is shown once, with a copy
//                        control, and the one-time password is spent only
//                        after the box "I have kept this key" is ticked.
//   KeySignInScreen      the sign-in of a node that says its admin is a
//                        key (`keyAdmin`).
//   KeyConfirmHost       the small box "Secret key to confirm", where a
//                        passkey is touched today: a page that changes the
//                        vault asks through `useKeyConfirm()`, at EVERY
//                        change.
//
// What each button asks of the node, and in which order, is
// src/lib/admin-key-setup.ts, which is tested by itself; the screens call
// those steps and nothing else sends anything.
//
// THE PAGE KEEPS NOTHING OF THE KEY. A typed key is read from its field
// when the form is sent and is not put in the screen's state; its 32 bytes
// are wiped when the node has answered (`withKey`). A made key's text is in
// this screen's state while it is shown, and is gone when the screen is.
// Nothing here writes to a storage, to the address or to a log.
//
// THE FIELDS ARE PASSWORDS TO A BROWSER, ON PURPOSE: the key is meant to be
// kept in a password manager, which goes by a field's type and its
// `autocomplete`.
//   - A key that is typed or pasted (sign-in, a key of one's own, the box
//     at a change): type "password", autocomplete "current-password", name
//     "password": the site's password, which a manager fills.
//   - The made key: type "password", autocomplete "new-password", read
//     only: a new password, which a manager offers to keep when its form
//     is sent ("Finish set-up"). It is hidden like any password until the
//     person shows it; "Copy" works either way.
//   - Before each, a field that says whose password it is (`Who`): the
//     node's own name for its admin. Without it a manager takes the
//     nearest text field for the user's name, which on the set-up screen
//     is the one-time password.
//   - The one-time password is NOT a password to a browser (a text field,
//     "one-time-code", as on the passkey's screen): a manager must not
//     keep it in the key's place.
import {
    type CSSProperties,
    type FormEvent,
    type ReactNode,
    createContext,
    useCallback,
    useContext,
    useRef,
    useState,
} from "react";

import { Button } from "@shared/shadcn/ui/button";
import { Checkbox } from "@shared/shadcn/ui/checkbox";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import { RadioGroup, RadioGroupItem } from "@shared/shadcn/ui/radio-group";

import { readKey } from "../lib/admin-key";
import {
    finishMadeKey,
    keyNotGiven,
    makeAdminKey,
    setUpOwnKey,
    signInByKey,
} from "../lib/admin-key-setup";
import {
    type AdminLoginState,
    type KeyRoute,
    type VaultOutcome,
} from "../lib/admin-login";
import { Failure, Note, Screen, hostOf, said } from "./screens";

/** The node's own name for its admin: what a password manager files the key under. */
const ADMIN_NAME = "admin";

const NO_KEY_TYPED = "Paste or type the secret key first.";

/**
 * Whose password the key is, for a password manager: a field it reads and
 * a person does not see (the name is always the same).
 */
const Who = () => (
    <input
        type="text"
        name="username"
        autoComplete="username"
        value={ADMIN_NAME}
        readOnly
        tabIndex={-1}
        aria-hidden="true"
        className="sr-only"
    />
);

/**
 * The way in without a passkey, at first set-up. `onBack`: back to the
 * passkey's screen.
 */
export const OtherOptionsScreen = ({
    state,
    node,
    onDone,
    onBack,
}: {
    state: AdminLoginState;
    node: KeyRoute;
    /** `vault`: what the set-up did to the node's vault. */
    onDone: (vault?: VaultOutcome) => Promise<void> | void;
    onBack: () => void;
}) => {
    const [password, setPassword] = useState("");
    const [choice, setChoice] = useState<"make" | "own">("make");
    /** The text of the key the page made, while it is shown: nothing before, and nothing once this screen is gone. */
    const [made, setMade] = useState<string>();
    const [shown, setShown] = useState(false);
    const [kept, setKept] = useState(false);
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState<string>();
    const [note, setNote] = useState<string>();
    const own = useRef<HTMLInputElement>(null);

    /** "Continue": a new key is made and shown, or the person's own is set up. */
    const next = async (event: FormEvent) => {
        event.preventDefault();
        if (busy || !password) return;
        if (choice === "own" && !own.current?.value.trim()) {
            setFailure(NO_KEY_TYPED);
            return;
        }
        setBusy(true);
        setFailure(undefined);
        setNote(undefined);
        try {
            if (choice === "make") setMade(await makeAdminKey(node, password));
            else await onDone(await setUpOwnKey(node, password, own.current?.value));
        } catch (e) {
            setFailure(said(e));
        } finally {
            setBusy(false);
        }
    };

    /** "Finish set-up": the one-time password is used up by this, and by nothing before it. */
    const finish = async (event: FormEvent) => {
        event.preventDefault();
        if (busy || made === undefined) return;
        setBusy(true);
        setFailure(undefined);
        try {
            await onDone(await finishMadeKey(node, password, made, kept));
        } catch (e) {
            setFailure(said(e));
        } finally {
            setBusy(false);
        }
    };

    const copy = async () => {
        if (made === undefined) return;
        try {
            await navigator.clipboard.writeText(made);
            setNote("Copied. Put it in your password manager now.");
        } catch {
            setNote(
                "This browser did not let the page copy the key. Show it, and copy it by hand.",
            );
        }
    };

    /** The key that was shown is given up: a new one is made the next time. */
    const startAgain = () => {
        setMade(undefined);
        setShown(false);
        setKept(false);
        setFailure(undefined);
        setNote(undefined);
    };

    if (made !== undefined)
        return (
            <Screen
                // (Its own form, and none of the fields of the screen before it.)
                key="shown"
                testId="admin-key-shown"
                title="Your admin secret key. It is shown once."
            >
                <form className="space-y-4" onSubmit={(e) => void finish(e)}>
                    <Who />
                    <div className="space-y-2">
                        <Label htmlFor="admin-key-made">Secret key</Label>
                        <div className="flex gap-2">
                            <Input
                                id="admin-key-made"
                                data-testid="admin-key-made"
                                name="password"
                                type={shown ? "text" : "password"}
                                autoComplete="new-password"
                                autoCapitalize="off"
                                autoCorrect="off"
                                spellCheck={false}
                                className="font-mono"
                                readOnly
                                value={made}
                            />
                            <Button
                                type="button"
                                variant="outline"
                                data-testid="admin-key-show"
                                onClick={() => setShown((now) => !now)}
                            >
                                {shown ? "Hide" : "Show"}
                            </Button>
                            <Button
                                type="button"
                                variant="outline"
                                data-testid="admin-key-copy"
                                onClick={() => void copy()}
                            >
                                Copy
                            </Button>
                        </div>
                    </div>
                    <p className="text-sm leading-relaxed">
                        This page does not keep it and cannot show it again.
                    </p>
                    <div className="flex items-center space-x-2">
                        <Checkbox
                            id="admin-key-kept"
                            data-testid="admin-key-kept"
                            checked={kept}
                            disabled={busy}
                            onCheckedChange={(ticked) => setKept(ticked === true)}
                        />
                        <Label htmlFor="admin-key-kept">I have kept this key</Label>
                    </div>
                    {failure ? <Failure>{failure}</Failure> : null}
                    {note ? <Note>{note}</Note> : null}
                    <Button
                        type="submit"
                        className="w-full"
                        data-testid="admin-key-finish"
                        disabled={busy || !kept}
                    >
                        {busy ? "Setting up…" : "Finish set-up"}
                    </Button>
                    <p className="text-center">
                        <Button
                            type="button"
                            variant="link"
                            size="sm"
                            className="text-muted-foreground"
                            data-testid="admin-key-start-again"
                            disabled={busy}
                            onClick={startAgain}
                        >
                            Back
                        </Button>
                    </p>
                </form>
            </Screen>
        );

    return (
        <Screen
            key="options"
            testId="admin-key-options"
            title={`Set up the admin of ${hostOf(state)} without a passkey`}
            description="A secret key takes the passkey's place. Whoever holds it is this node's admin. The node keeps no copy of it. Keep it in your password manager."
        >
            <form className="space-y-4" onSubmit={(e) => void next(e)}>
                <div className="space-y-2">
                    <Label htmlFor="admin-key-password">One-time password</Label>
                    <Input
                        id="admin-key-password"
                        // A one-time code, and not a password to a browser: see the head of this file.
                        type="text"
                        autoComplete="one-time-code"
                        autoCapitalize="off"
                        autoCorrect="off"
                        spellCheck={false}
                        style={{ WebkitTextSecurity: "disc" } as CSSProperties}
                        autoFocus
                        value={password}
                        disabled={busy}
                        onChange={(e) => setPassword(e.target.value)}
                    />
                </div>
                <RadioGroup
                    className="gap-3"
                    value={choice}
                    disabled={busy}
                    onValueChange={(value) => {
                        setChoice(value === "own" ? "own" : "make");
                        setFailure(undefined);
                    }}
                >
                    <div className="flex items-center space-x-2">
                        <RadioGroupItem
                            value="make"
                            id="admin-key-choose-make"
                            data-testid="admin-key-choose-make"
                        />
                        <Label htmlFor="admin-key-choose-make">
                            Make a new secret key for me
                        </Label>
                    </div>
                    <div className="flex items-center space-x-2">
                        <RadioGroupItem
                            value="own"
                            id="admin-key-choose-own"
                            data-testid="admin-key-choose-own"
                        />
                        <Label htmlFor="admin-key-choose-own">
                            Use a secret key I already have
                        </Label>
                    </div>
                </RadioGroup>
                {choice === "own" ? (
                    <div className="space-y-2">
                        <Who />
                        <Label htmlFor="admin-key-own">Secret key</Label>
                        <Input
                            id="admin-key-own"
                            data-testid="admin-key-own"
                            ref={own}
                            name="password"
                            type="password"
                            autoComplete="current-password"
                            autoCapitalize="off"
                            autoCorrect="off"
                            spellCheck={false}
                            className="font-mono"
                            disabled={busy}
                            aria-describedby="admin-key-own-advice"
                        />
                        <p
                            id="admin-key-own-advice"
                            data-testid="admin-key-own-advice"
                            className="text-muted-foreground text-xs leading-relaxed"
                        >
                            Use a key that was made at random. A key made from
                            a phrase can be guessed by someone who copies the
                            node’s disk.
                        </p>
                    </div>
                ) : null}
                {failure ? <Failure>{failure}</Failure> : null}
                <Button
                    type="submit"
                    className="w-full"
                    data-testid="admin-key-continue"
                    disabled={busy || !password}
                >
                    {busy ? "Asking the node…" : "Continue"}
                </Button>
                <p className="text-center">
                    <Button
                        type="button"
                        variant="link"
                        size="sm"
                        className="text-muted-foreground"
                        data-testid="admin-key-back"
                        disabled={busy}
                        onClick={onBack}
                    >
                        Back to the passkey
                    </Button>
                </p>
            </form>
            <p className="text-muted-foreground text-xs leading-relaxed">
                A key of your own must be a well-formed secret key (the 5…,
                K… or L… form); anything else is refused on this page before
                anything is sent.
            </p>
        </Screen>
    );
};

/**
 * The node's admin is a secret key, and the visitor is not signed in or the
 * node's vault is not unlocked. `locked`: the one sentence for a visitor
 * who is signed in and not let in, as on the passkey's screen.
 */
export const KeySignInScreen = ({
    state,
    node,
    onDone,
    locked,
}: {
    state: AdminLoginState;
    node: KeyRoute;
    locked?: string;
    /** `vault`: what the sign-in did to the node's vault. */
    onDone: (vault?: VaultOutcome) => Promise<void> | void;
}) => {
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState<string>();
    const field = useRef<HTMLInputElement>(null);

    const signIn = async (event: FormEvent) => {
        event.preventDefault();
        if (busy) return;
        if (!field.current?.value.trim()) {
            setFailure(NO_KEY_TYPED);
            return;
        }
        setBusy(true);
        setFailure(undefined);
        try {
            await onDone(await signInByKey(node, field.current.value));
        } catch (e) {
            setFailure(said(e));
        } finally {
            setBusy(false);
        }
    };

    return (
        <Screen
            testId="admin-key-sign-in"
            title={`Node admin of ${hostOf(state)}`}
            description="Sign in with the secret key that was set up for this node's admin."
        >
            {locked && !busy ? (
                <p
                    className="text-sm leading-relaxed"
                    role="status"
                    data-testid="admin-login-vault"
                >
                    {locked}
                </p>
            ) : null}
            <form className="space-y-4" onSubmit={(e) => void signIn(e)}>
                <Who />
                <div className="space-y-2">
                    <Label htmlFor="admin-key-sign-in-key">Secret key</Label>
                    <Input
                        id="admin-key-sign-in-key"
                        data-testid="admin-key-sign-in-key"
                        ref={field}
                        name="password"
                        type="password"
                        autoComplete="current-password"
                        autoCapitalize="off"
                        autoCorrect="off"
                        spellCheck={false}
                        className="font-mono"
                        autoFocus
                        disabled={busy}
                    />
                </div>
                {failure ? <Failure>{failure}</Failure> : null}
                <Button
                    type="submit"
                    className="w-full"
                    data-testid="admin-key-sign-in-send"
                    disabled={busy}
                >
                    {busy ? "Signing in…" : "Sign in"}
                </Button>
            </form>
            <p className="text-muted-foreground text-xs leading-relaxed">
                The node keeps no copy of this key. Without it, what the
                node’s vault holds cannot be opened.
            </p>
        </Screen>
    );
};

// ------------------------------------------------ "Secret key to confirm"

/** Asks the person for the admin's secret key: its 32 bytes, which whoever asked wipes. Rejects if the box was closed. */
type AskKey = () => Promise<Uint8Array>;

const KeyConfirm = createContext<AskKey>(() => Promise.reject(keyNotGiven()));

/**
 * What a page that changes the node's vault asks the key with, on a node
 * whose admin is a key: `vaultAdmin().change(…, { key: askKey, … })`. The
 * box is put up at each call, and nothing of an earlier answer is kept.
 */
export const useKeyConfirm = (): AskKey => useContext(KeyConfirm);

/** The box itself, once for all the admin pages. */
export const KeyConfirmHost = ({ children }: { children: ReactNode }) => {
    const [open, setOpen] = useState(false);
    const [failure, setFailure] = useState<string>();
    /** Who is waiting for the key, while the box is up. */
    const waiting = useRef<
        { give: (key: Uint8Array) => void; refuse: (why: Error) => void } | undefined
    >(undefined);
    const field = useRef<HTMLInputElement>(null);

    const askKey = useCallback<AskKey>(
        () =>
            new Promise<Uint8Array>((give, refuse) => {
                // One box at a time: a change asked while it is up ends the earlier one, as not given.
                waiting.current?.refuse(keyNotGiven());
                waiting.current = { give, refuse };
                setFailure(undefined);
                setOpen(true);
            }),
        [],
    );

    /** Closed without a key: whoever asked is told, and changes nothing. */
    const close = () => {
        waiting.current?.refuse(keyNotGiven());
        waiting.current = undefined;
        if (field.current) field.current.value = "";
        setOpen(false);
    };

    const confirm = async (event: FormEvent) => {
        event.preventDefault();
        // (Submit events pass through the portal into the form of the page that asked.)
        event.stopPropagation();
        const asked = waiting.current;
        if (!asked) return;
        if (!field.current?.value.trim()) {
            setFailure(NO_KEY_TYPED);
            return;
        }
        try {
            // Read here: a text that is no key is said in the box, which stays up, and nothing is sent.
            const key = await readKey(field.current.value);
            if (waiting.current !== asked) {
                // The box was closed meanwhile: nobody is waiting for these bytes.
                key.fill(0);
                return;
            }
            waiting.current = undefined;
            if (field.current) field.current.value = "";
            setOpen(false);
            asked.give(key);
        } catch (e) {
            setFailure(said(e));
        }
    };

    return (
        <KeyConfirm.Provider value={askKey}>
            {children}
            <Dialog
                open={open}
                onOpenChange={(now) => {
                    if (!now) close();
                }}
            >
                <DialogContent data-testid="admin-key-confirm">
                    <form className="space-y-4" onSubmit={(e) => void confirm(e)}>
                        <DialogHeader>
                            <DialogTitle>Secret key to confirm</DialogTitle>
                            <DialogDescription>
                                This changes what the node’s vault holds. The
                                admin’s secret key is asked for at each change,
                                and this page keeps nothing of it.
                            </DialogDescription>
                        </DialogHeader>
                        <Who />
                        <div className="space-y-2">
                            <Label htmlFor="admin-key-confirm-key">Secret key</Label>
                            <Input
                                id="admin-key-confirm-key"
                                data-testid="admin-key-confirm-key"
                                ref={field}
                                name="password"
                                type="password"
                                autoComplete="current-password"
                                autoCapitalize="off"
                                autoCorrect="off"
                                spellCheck={false}
                                className="font-mono"
                                autoFocus
                            />
                        </div>
                        {failure ? <Failure>{failure}</Failure> : null}
                        <DialogFooter>
                            <Button
                                type="button"
                                variant="outline"
                                data-testid="admin-key-confirm-cancel"
                                onClick={close}
                            >
                                Cancel
                            </Button>
                            <Button type="submit" data-testid="admin-key-confirm-send">
                                Confirm
                            </Button>
                        </DialogFooter>
                    </form>
                </DialogContent>
            </Dialog>
        </KeyConfirm.Provider>
    );
};
