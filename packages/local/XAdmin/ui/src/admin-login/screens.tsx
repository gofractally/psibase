// The screens shown in the place of the admin pages to a visitor the node
// does not take for an admin (gofractally/psibase#2395): see gate.tsx.
// (The screens of an admin whose way in is a secret key, reached from the
// one link "Other options" here, are key-screens.tsx.)
import { KeyRound } from "lucide-react";
import { type CSSProperties, type FormEvent, type ReactNode, useState } from "react";

import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

import {
    type AdminLoginState,
    CANNOT_ENROLL,
    TOUCH_AGAIN,
    type VaultOutcome,
    type adminLogin,
    canEnroll,
    wasCancelled,
} from "../lib/admin-login";

type Node = ReturnType<typeof adminLogin>;

/** The host the heading names: the network's root host (a node without a chain has no name). */
export const hostOf = (state: AdminLoginState) =>
    state.rootHost || state.rpId || window.location.hostname;

export const Screen = ({
    testId,
    title,
    description,
    children,
}: {
    testId: string;
    title: string;
    description?: string;
    children: ReactNode;
}) => (
    <div
        className="flex min-h-dvh w-full items-center justify-center px-4 py-16"
        data-testid={testId}
    >
        <Card className="w-full max-w-md">
            <CardHeader>
                <div className="bg-sidebar-primary text-sidebar-primary-foreground mb-2 flex size-8 items-center justify-center rounded-lg">
                    <KeyRound className="size-4" />
                </div>
                <CardTitle>
                    <h1>{title}</h1>
                </CardTitle>
                {description ? (
                    <CardDescription>{description}</CardDescription>
                ) : null}
            </CardHeader>
            <CardContent className="space-y-4">{children}</CardContent>
        </Card>
    </div>
);

export const Failure = ({ children }: { children: ReactNode }) => (
    <p
        className="text-destructive text-sm"
        role="alert"
        data-testid="admin-login-error"
    >
        {children}
    </p>
);

export const Note = ({ children }: { children: ReactNode }) => (
    <p className="text-muted-foreground text-sm" data-testid="admin-login-note">
        {children}
    </p>
);

const Code = ({ children }: { children: ReactNode }) => (
    <code className="bg-muted rounded px-1 py-0.5 font-mono text-xs break-words">
        {children}
    </code>
);

export const said = (e: unknown) => (e instanceof Error ? e.message : String(e));

export const DevPasswordScreen = ({
    state,
    node,
    onDone,
}: {
    state: AdminLoginState;
    node: Node;
    onDone: () => Promise<void> | void;
}) => {
    const [password, setPassword] = useState("");
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState<string>();

    const submit = async (event: FormEvent) => {
        event.preventDefault();
        if (busy || !password) return;
        setBusy(true);
        setFailure(undefined);
        try {
            await node.devPassword(password);
            setPassword("");
            await onDone();
        } catch (e) {
            setFailure(said(e));
        } finally {
            setBusy(false);
        }
    };

    return (
        <Screen
            testId="admin-login-dev-password"
            title={`Node admin of ${hostOf(state)}`}
            description="Sign in with the development password for this test node."
        >
            <form className="space-y-4" onSubmit={(e) => void submit(e)}>
                <div className="space-y-2">
                    <Label htmlFor="admin-login-password">Development password</Label>
                    <Input
                        id="admin-login-password"
                        type="password"
                        autoComplete="current-password"
                        autoFocus
                        value={password}
                        disabled={busy}
                        onChange={(e) => setPassword(e.target.value)}
                    />
                </div>
                {state.signedIn ? <Note>You are signed in, but the node’s vault is locked.</Note> : null}
                {failure ? <Failure>{failure}</Failure> : null}
                <Button type="submit" className="w-full" disabled={busy || !password}>
                    {busy ? "Signing in…" : "Sign in"}
                </Button>
            </form>
        </Screen>
    );
};

/**
 * No passkey is enrolled and enrolment is armed: the one-time password, then
 * a passkey. `onOther`: the one small link under the button, to the way in
 * without a passkey (key-screens.tsx), which is offered nowhere else.
 */
export const EnrollScreen = ({
    state,
    node,
    onDone,
    onOther,
}: {
    state: AdminLoginState;
    node: Node;
    /** `vault`: what the sign-in did to the node's vault (the banner of the admin pages says it). */
    onDone: (vault?: VaultOutcome) => Promise<void> | void;
    onOther?: () => void;
}) => {
    const [password, setPassword] = useState("");
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState<string>();
    const [note, setNote] = useState<string>();
    const able = canEnroll();

    const submit = async (event: FormEvent) => {
        event.preventDefault();
        if (busy || !password) return;
        setBusy(true);
        setFailure(undefined);
        setNote(undefined);
        try {
            await onDone(
                await node.enroll(password, navigator.credentials, () =>
                    setNote(TOUCH_AGAIN),
                ),
            );
        } catch (e) {
            // (The password is not spent by a prompt that was closed: the same one enrols.)
            if (wasCancelled(e))
                setNote(
                    "The passkey prompt was closed, and nothing was enrolled. You can try again.",
                );
            else setFailure(said(e));
        } finally {
            setBusy(false);
        }
    };

    return (
        <Screen
            testId="admin-login-enroll"
            title={`Set up the admin passkey for ${hostOf(state)}`}
            description="This node has no admin passkey yet. Enter the one-time password the node was started with, and your passkey becomes the way to sign in as the node's admin. The password is used up by it."
        >
            {able ? (
                <form
                    className="space-y-4"
                    onSubmit={(e) => void submit(e)}
                    autoComplete="off"
                >
                    <div className="space-y-2">
                        <Label htmlFor="admin-login-password">
                            One-time password
                        </Label>
                        <Input
                            id="admin-login-password"
                            // A ONE-TIME CODE, AND NOT A PASSWORD TO A BROWSER: a field of type "password" is
                            // offered to the password manager to keep (Safari: "Save Password?" for a
                            // password that is used up by this very form). A text field, masked as it was.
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
                    {failure ? <Failure>{failure}</Failure> : null}
                    {note ? <Note>{note}</Note> : null}
                    <Button
                        type="submit"
                        className="w-full"
                        disabled={busy || !password}
                    >
                        {busy ? "Waiting for the passkey…" : "Enrol a passkey"}
                    </Button>
                </form>
            ) : (
                <Failure>{CANNOT_ENROLL}</Failure>
            )}
            {onOther ? (
                <p className="text-center">
                    <Button
                        type="button"
                        variant="link"
                        size="sm"
                        className="text-muted-foreground"
                        data-testid="admin-login-other-options"
                        disabled={busy}
                        onClick={onOther}
                    >
                        Other options
                    </Button>
                </p>
            ) : null}
        </Screen>
    );
};

/** No passkey is enrolled and none can be: how one is, and nothing else. */
export const NotArmedScreen = ({ state }: { state: AdminLoginState }) => (
    <Screen
        testId="admin-login-not-armed"
        title={`${hostOf(state)} has no admin passkey`}
    >
        <p className="text-sm leading-relaxed">
            To enrol one, start the node with the environment variable{" "}
            <Code>PSIBASE_ADMIN_ENROLL_PASSWORD</Code> set to a one-time
            password of at least 16 characters, then open this page again.
        </p>
    </Screen>
);

/**
 * A passkey is enrolled, and the visitor is not signed in or the node's
 * vault is not unlocked. `locked`: the one sentence for a visitor who is
 * signed in and not let in (the vault's own, or that the node is locked).
 */
export const SignInScreen = ({
    state,
    node,
    onDone,
    locked,
}: {
    state: AdminLoginState;
    node: Node;
    locked?: string;
    /** `vault`: what the sign-in did to the node's vault (the banner of the admin pages says it). */
    onDone: (vault?: VaultOutcome) => Promise<void> | void;
}) => {
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState<string>();
    const [note, setNote] = useState<string>();

    const signIn = async () => {
        if (busy) return;
        setBusy(true);
        setFailure(undefined);
        setNote(undefined);
        try {
            await onDone(await node.signIn(navigator.credentials));
        } catch (e) {
            if (wasCancelled(e))
                setNote("The passkey prompt was closed. You can try again.");
            else setFailure(said(e));
        } finally {
            setBusy(false);
        }
    };

    return (
        <Screen
            testId="admin-login-sign-in"
            title={`Node admin of ${hostOf(state)}`}
            description="Sign in with the passkey that was enrolled for this node's admin."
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
            {failure ? <Failure>{failure}</Failure> : null}
            {note ? <Note>{note}</Note> : null}
            <Button
                className="w-full"
                disabled={busy}
                onClick={() => void signIn()}
            >
                {busy ? "Waiting for the passkey…" : "Sign in with your passkey"}
            </Button>
            <p className="text-muted-foreground text-xs leading-relaxed">
                A lost passkey is reset by starting the node with{" "}
                <Code>--admin-reset-passkey</Code>.
            </p>
        </Screen>
    );
};
