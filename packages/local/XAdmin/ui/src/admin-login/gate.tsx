// THE GATE BEFORE THE ADMIN PAGES (gofractally/psibase#2395).
//
// The node is asked who this visitor is to it (`GET /admin-login/state`)
// before anything of the admin pages is drawn, and so before any of their
// requests is made:
//
//   the node has no such route (an older node)       the admin pages, as before
//   signed in by passkey                              the admin pages
//   a passkey is enrolled, not signed in by it        "Sign in with your passkey", and nothing else
//   none is enrolled, enrolment is armed              the one-time password, and nothing else
//   none is enrolled, enrolment is not armed,
//     the node takes the visitor for an admin         the admin pages (a node run without a passkey)
//     it does not                                     how one is enrolled, and nothing else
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

import { queryClient } from "@shared/lib/query-client";

import { Button } from "@shared/shadcn/ui/button";

import {
    type AdminLoginState,
    adminLogin,
    screenFor,
} from "../lib/admin-login";
import {
    adminWatcher,
    closeAdminSockets,
    forgetAdminTokens,
    setAdminSignedIn,
} from "../lib/admin-fetch";
import { oneAtATime } from "../lib/admin-watch";
import { EnrollScreen, NotArmedScreen, Screen, SignInScreen } from "./screens";

const node = adminLogin();

/** What the admin pages know of the sign-in. */
interface AdminLoginContext {
    /** The node's word; nothing from a node without the routes. */
    state?: AdminLoginState;
    /** Signed in by passkey: "Sign out" is offered. */
    canSignOut: boolean;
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
    | { status: "known"; state: AdminLoginState | undefined };

/** How often the node is asked again while it does not answer. */
const RETRY = 3000;

export const AdminLoginGate = ({ children }: { children: ReactNode }) => {
    const [asked, setAsked] = useState<Asked>({ status: "asking" });
    /** Whether the admin pages were what was last shown. */
    const inside = useRef(false);

    const refresh = useCallback(async () => {
        let state: AdminLoginState | undefined;
        try {
            state = await node.state();
        } catch (e) {
            // No answer, or not one a node gives: the node is not there. The
            // admin pages go (they would only ask a node that is not
            // answering), and the question is put again until it is.
            if (inside.current) closeAdminSockets();
            inside.current = false;
            const why = e instanceof Error ? e.message : String(e);
            setAsked((was) => ({
                status: "unreachable",
                why,
                state: was.status === "asking" ? undefined : was.state,
            }));
            return;
        }
        const admitted = screenFor(state) === "admin" || screenFor(state) === "open";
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
        setAsked({ status: "known", state });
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

    const context = useMemo<AdminLoginContext>(
        () =>
            state
                ? {
                      state,
                      canSignOut: state.signedIn,
                      signOut: async () => {
                          // The node ends the session's tokens with it;
                          // the page lets go of its copies whether or not
                          // the node was reached.
                          try {
                              await node.signOut();
                          } finally {
                              forgetAdminTokens();
                          }
                          await refresh();
                      },
                  }
                : none,
        [state, refresh],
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

    const screen = screenFor(state);

    if (state && screen === "enroll")
        return <EnrollScreen state={state} node={node} onDone={refresh} />;
    if (state && screen === "not-armed") return <NotArmedScreen state={state} />;
    if (state && screen === "sign-in")
        return <SignInScreen state={state} node={node} onDone={refresh} />;

    return <Context.Provider value={context}>{children}</Context.Provider>;
};
