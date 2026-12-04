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
    useState,
} from "react";

import { Button } from "@shared/shadcn/ui/button";

import {
    type AdminLoginState,
    adminLogin,
    screenFor,
} from "../lib/admin-login";
import { forgetAdminTokens, setAdminSignedIn } from "../lib/admin-fetch";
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
    | { status: "failed"; why: string }
    | { status: "known"; state: AdminLoginState | undefined };

export const AdminLoginGate = ({ children }: { children: ReactNode }) => {
    const [asked, setAsked] = useState<Asked>({ status: "asking" });

    const refresh = useCallback(async () => {
        try {
            const state = await node.state();
            // Before the admin pages are drawn for it: what their requests
            // to other hosts carry depends on it.
            setAdminSignedIn(state?.signedIn ?? false);
            setAsked({ status: "known", state });
        } catch (e) {
            setAsked({
                status: "failed",
                why: e instanceof Error ? e.message : String(e),
            });
        }
    }, []);

    useEffect(() => {
        void refresh();
    }, [refresh]);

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
    if (asked.status === "failed")
        return (
            <Screen
                testId="admin-login-failed"
                title="Node admin"
                description="The node did not say whether you are signed in."
            >
                <p
                    className="text-destructive text-sm"
                    role="alert"
                    data-testid="admin-login-error"
                >
                    {asked.why}
                </p>
                <Button
                    onClick={() => {
                        setAsked({ status: "asking" });
                        void refresh();
                    }}
                >
                    Try again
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
