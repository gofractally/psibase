// THE GATE BEFORE THE ADMIN PAGES (gofractally/psibase#2395).
//
// The node is asked who this visitor is to it (`GET /admin-login/state`)
// before anything of the admin pages is drawn, and so before any of their
// requests is made:
//
//   the node has no such route (an older node)       the admin pages, as before
//   signed in by passkey                              the admin pages
//   a passkey is enrolled, not signed in by it        "Sign in with your passkey", and nothing else
//   the admin is a secret key, not signed in by it    the secret key's field, and nothing else
//   none is enrolled, development password enabled    the development password
//   none is enrolled, enrolment is armed              the one-time password, and nothing else
//                                                     (a passkey; under its button, one link to
//                                                     the way in without one: key-screens.tsx)
//   none is enrolled, enrolment is not armed,
//     the node takes the visitor for an admin         the admin pages (a node run without a passkey)
//     it does not                                     how one is enrolled, and nothing else
//
// AND NOTHING BUT THE SIGN-IN'S SCREENS UNTIL THE NODE'S VAULT IS UNLOCKED
// (rust/node/psinode/VAULT.md; `gateScreen` in src/lib/admin-login.ts). A
// node whose vault is not unlocked answers this host and no other, and
// does nothing: so a visitor the node lets in is asked one thing more, the
// vault's state (`GET /vault`, this host), and the admin pages are drawn
// only when it is unlocked (or was unlocked by the node's development
// secret, which their banner then says). `none`, `locked`, and not known
// (not read yet, or no answer that is one) are the sign-in screen: no
// shell, no navigation, no page behind a banner, and no request but the
// two questions. A session that signed in and unlocked nothing (a waiting
// passkey, one that gives no secret, a refusal) stays on the sign-in
// screen with the one sentence; a waiting passkey therefore reaches
// nothing, the approval of itself included: another admin, whose passkey
// unlocks the vault, approves it from their own unlocked session. The
// address is left as it is while a screen is up (the router is not
// mounted), so a link into the admin pages opens where it points once the
// vault is unlocked. While the pages are shown the two questions are put
// again every few seconds: a vault that is locked meanwhile takes the
// pages away within one of them.
//
// On a node that has a passkey, or is waiting for one to be enrolled, the
// passkey is the one way to the admin pages here: also for a visitor the
// node would answer as an admin anyway (it does so for any connection from
// its own machine). Someone at the machine who opens this page sees the
// same screen as someone far away.
//
// THE QUESTION IS ASKED AGAIN whenever an answer of the node's puts it in
// doubt: any request of the pages that is answered 401, or not at all, and
// any WebSocket of the node's that closes (src/lib/admin-watch.ts). A tab
// left open while the node is started again, the session runs out, the
// visitor signs out elsewhere or the passkey is reset then shows the screen
// for what the node says now, within one of the pages' own requests, and
// not a panel's "connection error". While a screen is up nothing of the
// admin pages is drawn, so nothing asks the admin routes and no stream is
// held; the tokens in memory are dropped. A node that does not answer the
// question at all is a connection error, said as one, and asked again every
// few seconds: when it answers, its answer decides what is shown.
//
// THIS IS WHAT A PERSON SEES, NOT WHAT PROTECTS THE NODE. Who may do what
// is the node's to decide, on every request: a visitor who gets past this
// screen by other means gets pages whose every request the node refuses,
// and one the node takes for an admin can ask it anything without this page.
import {
    type ReactNode,
    createContext,
    useCallback,
    useContext,
    useEffect,
    useMemo,
    useRef,
    useState,
} from "react";

import { onlineManager } from "@tanstack/react-query";

import { queryClient } from "@shared/lib/query-client";

import { Button } from "@shared/shadcn/ui/button";

import {
    type AdminLoginState,
    type VaultKnown,
    type VaultOutcome,
    adminLogin,
    gateScreen,
    lockedWords,
    screenFor,
} from "../lib/admin-login";
import {
    adminWatcher,
    closeAdminSockets,
    forgetAdminTokens,
    setAdminSignedIn,
} from "../lib/admin-fetch";
import { pageCurve } from "../lib/admin-key-curve";
import { keyRoute } from "../lib/admin-key-route";
import { oneAtATime } from "../lib/admin-watch";
import { signOutForgetting } from "../lib/handover-return";
import {
    afterRead,
    notKnownWords,
    pagesTakeNoPress,
} from "../lib/gate-hold";
import {
    checkNewBuild,
    setNewBuildLocked,
    workHeld,
} from "../lib/new-build-page";
import {
    KeyConfirmHost,
    KeySignInScreen,
    OtherOptionsScreen,
} from "./key-screens";
import {
    DevPasswordScreen,
    EnrollScreen,
    NotArmedScreen,
    Screen,
    SignInScreen,
} from "./screens";

/** The tab's own storage, where the browser gives one. */
const tabStore = () => {
    try {
        return window.sessionStorage;
    } catch {
        return undefined;
    }
};

const node = adminLogin();
/** The requests of an admin who is a secret key (src/lib/admin-key-route.ts): the key's screens are handed these, the passkey's the others. */
const keys = keyRoute(undefined, pageCurve);

/** What the admin pages know of the sign-in. */
interface AdminLoginContext {
    /** The node's word; nothing from a node without the routes. */
    state?: AdminLoginState;
    /** Signed in by passkey: "Sign out" is offered. */
    canSignOut: boolean;
    /** The node's vault as it was last read: the pages are shown only while it is open. */
    vault?: VaultKnown;
    signOut: () => Promise<void>;
}

const none: AdminLoginContext = {
    canSignOut: false,
    signOut: async () => undefined,
};

const Context = createContext<AdminLoginContext>(none);

export const useAdminLogin = () => useContext(Context);

type Asked =
    | { status: "asking" }
    /** The node did not answer the question; `state`: its last answer, if it ever gave one. */
    | { status: "unreachable"; why: string; state?: AdminLoginState }
    | { status: "known"; state: AdminLoginState | undefined; vault: VaultKnown };

/**
 * First set-up: the passkey's screen, which is what is offered. The way in
 * without a passkey (gofractally/psibase#3019) is behind the one link under
 * its button, and is shown for as long as this is: a node that gets an
 * admin meanwhile takes it away with everything typed in it.
 */
const SetUp = ({
    state,
    onDone,
}: {
    state: AdminLoginState;
    onDone: (vault?: VaultOutcome) => Promise<void> | void;
}) => {
    const [other, setOther] = useState(false);
    return other ? (
        <OtherOptionsScreen
            state={state}
            node={keys}
            onDone={onDone}
            onBack={() => setOther(false)}
        />
    ) : (
        <EnrollScreen
            state={state}
            node={node}
            onDone={onDone}
            onOther={() => setOther(true)}
        />
    );
};

/** How often the node is asked again while it does not answer. */
const RETRY = 3000;
/** How soon it is asked again while the pages are shown and its last answer is not known. */
const QUIET_RETRY = 1500;
/** What the page says of a node that answered who the visitor is and not whether its vault is open. */
const VAULT_NOT_SAID = "The node did not say whether its vault is open.";
/** How often the node is asked again while the admin pages are shown: a vault locked meanwhile takes them away. */
const WATCH = 5000;

export const AdminLoginGate = ({ children }: { children: ReactNode }) => {
    const [asked, setAsked] = useState<Asked>({ status: "asking" });
    /** What this page's last sign-in did to the vault (in memory only): the sign-in screen's sentence. */
    const [outcome, setOutcome] = useState<VaultOutcome>();
    /** Whether the admin pages were what was last shown. */
    const inside = useRef(false);
    /** The rounds of questions in a row that got no answer while the admin pages were shown: not known. */
    const [quiet, setQuiet] = useState(0);

    const refresh = useCallback(async () => {
        let state: AdminLoginState | undefined;
        /** Why the question got no answer, if it got none. */
        let silent: string | undefined;
        try {
            state = await node.state();
        } catch (e) {
            // No answer, or not one a node gives.
            silent = e instanceof Error ? e.message : String(e);
        }
        // The vault is asked only for a visitor the sign-in's own rule lets
        // in (anybody else is refused the answer, and is shown a screen
        // whatever it is). No answer that is one: not known.
        let vault: VaultKnown;
        if (silent === undefined && screenFor(state) === "admin")
            vault = await node.vault().catch(() => undefined);
        // THREE ANSWERS (src/lib/gate-hold.ts): yes, no, and not known.
        const next = afterRead(
            inside.current,
            silent !== undefined
                ? "silent"
                : { screen: screenFor(state), vaultKnown: vault !== undefined },
        );
        if (next === "keep") {
            // Not known, on pages that are shown: they stay as they are,
            // and the node is asked again soon (below).
            setQuiet((rounds) => rounds + 1);
            return;
        }
        setQuiet(0);
        if (next === "unreachable") {
            // Not known, with no pages shown: none is drawn on it, and no
            // sign-in screen says the node is locked. The question is put
            // again until it is answered.
            setAsked((was) => ({
                status: "unreachable",
                why: silent ?? VAULT_NOT_SAID,
                state: was.status === "asking" ? undefined : was.state,
            }));
            return;
        }
        const screen = gateScreen(state, vault);
        const admitted = screen === "admin" || screen === "open";
        if (!admitted && inside.current) {
            // The visitor is no longer who the pages were shown to: what the
            // pages held for that visitor is let go of. Their requests end
            // with them (nothing of them is drawn while a screen is up).
            forgetAdminTokens();
            closeAdminSockets();
            void queryClient.cancelQueries();
        }
        if (admitted && !inside.current) {
            // Let in (again): what the pages last heard, refusals among it,
            // is not shown as if it were news.
            queryClient.clear();
        }
        inside.current = admitted;
        // Before the admin pages are drawn for it: what their requests
        // to other hosts carry depends on it.
        setAdminSignedIn(state?.signedIn ?? false);
        setAsked({ status: "known", state, vault });
    }, []);

    /** `refresh`, once at a time however many answers call for it. */
    const recheck = useMemo(() => oneAtATime(refresh), [refresh]);

    useEffect(() => {
        void recheck();
        // A refusal, or silence, from any of the node's hosts: who the
        // visitor is to the node is asked again (src/lib/admin-watch.ts).
        return adminWatcher.onSuspicion(() => void recheck());
    }, [recheck]);

    useEffect(() => {
        if (asked.status !== "unreachable") return;
        const timer = setInterval(() => void recheck(), RETRY);
        return () => clearInterval(timer);
    }, [asked.status, recheck]);

    const state = asked.status === "known" ? asked.state : undefined;
    const vault = asked.status === "known" ? asked.vault : undefined;
    const screen = gateScreen(state, vault);
    const shown =
        asked.status === "known" && (screen === "admin" || screen === "open");
    // Whether the node serves another build of this page now
    // (src/lib/new-build.ts) is asked whenever what is shown changes: a
    // node started again is silence, then a sign-in screen. On a sign-in
    // screen the page reloads at once; on the pages, only with nothing typed.
    const showing = asked.status === "asking" ? "asking" : shown ? "pages" : asked.status === "unreachable" ? "unreachable" : "screen";
    useEffect(() => {
        if (showing === "asking") return;
        setNewBuildLocked(showing !== "pages");
        checkNewBuild();
    }, [showing]);

    // NOT KNOWN: asked again soon, and meanwhile the pages ask nothing new
    // of the node and send nothing (their queries and what they would send
    // wait, as they do with no network: the query client's own pause).
    const isQuiet = quiet > 0;
    useEffect(() => {
        if (!isQuiet) return;
        onlineManager.setOnline(false);
        const timer = setInterval(() => void recheck(), QUIET_RETRY);
        return () => {
            clearInterval(timer);
            onlineManager.setOnline(true);
        };
    }, [isQuiet, recheck]);

    /** (A node without the sign-in's routes has no vault to watch.) */
    const watched = shown && !!state;

    useEffect(() => {
        if (!watched) return;
        const timer = setInterval(() => void recheck(), WATCH);
        return () => clearInterval(timer);
    }, [watched, recheck]);

    /** A screen's sign-in is done: what the vault said is kept for the admin pages, then the node is asked who this is. */
    const signedIn = useCallback(
        async (said?: VaultOutcome) => {
            setOutcome(said);
            await refresh();
        },
        [refresh],
    );

    const context = useMemo<AdminLoginContext>(
        () =>
            state
                ? {
                      state,
                      canSignOut: state.signedIn,
                      vault,
                      signOut: async () => {
                          // The node ends the session's tokens with it;
                          // the page lets go of its copies whether or not
                          // the node was reached, and of what the tab
                          // keeps of a hand-over (lib/handover-return.ts).
                          try {
                              await signOutForgetting(() => node.signOut(), tabStore())();
                          } finally {
                              forgetAdminTokens();
                          }
                          await refresh();
                      },
                  }
                : none,
        [state, refresh, vault],
    );

    if (asked.status === "asking") return null;
    if (asked.status === "unreachable")
        return (
            <Screen
                testId="admin-login-unreachable"
                title="Connection error"
                description="The node is not answering."
            >
                <p className="text-muted-foreground text-sm">
                    This page asks it again every few seconds and goes on by
                    itself when it answers.
                </p>
                <p
                    className="text-destructive text-sm"
                    role="alert"
                    data-testid="admin-login-error"
                >
                    {asked.why}
                </p>
                <Button variant="outline" onClick={() => void recheck()}>
                    Ask it now
                </Button>
            </Screen>
        );

    if (state && screen === "dev-password")
        return <DevPasswordScreen state={state} node={node} onDone={signedIn} />;
    if (state && screen === "enroll")
        return <SetUp state={state} onDone={signedIn} />;
    if (state && screen === "not-armed") return <NotArmedScreen state={state} />;
    if (state && screen === "sign-in")
        return state.keyAdmin ? (
            <KeySignInScreen
                state={state}
                node={keys}
                onDone={signedIn}
                locked={lockedWords(state, outcome)}
            />
        ) : (
            <SignInScreen
                state={state}
                node={node}
                onDone={signedIn}
                locked={lockedWords(state, outcome)}
            />
        );

    const notKnown = notKnownWords(quiet);
    return (
        <Context.Provider value={context}>
            {notKnown && (
                <div
                    role="status"
                    data-testid="gate-not-known"
                    className="bg-destructive text-destructive-foreground fixed inset-x-0 top-0 z-50 px-4 py-2 text-center text-sm"
                >
                    {notKnown}
                </div>
            )}
            {/* (The pages as they were: no press is taken while it is not known.) */}
            <div
                data-testid="admin-pages"
                className="contents"
                inert={pagesTakeNoPress(quiet, workHeld())}
            >
                {/* The box that asks for the admin's secret key at a change to the vault (key-screens.tsx). */}
                <KeyConfirmHost>{children}</KeyConfirmHost>
            </div>
        </Context.Provider>
    );
};
