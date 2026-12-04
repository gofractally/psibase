// THE GATE BEFORE THE ADMIN PAGES (gofractally/psibase#2395).
//
// The node is asked who this visitor is to it (`GET /admin-login/state`)
// before anything of the admin pages is drawn, and so before any of their
// requests is made:
//
//   the node has no such route (an older node)      the admin pages, as before
//   the visitor is an admin (by any means)           the admin pages
//   a passkey is enrolled, the visitor is nobody     "Sign in with your passkey"
//   none is enrolled, enrolment is armed             the one-time password; a passkey is enrolled
//   none is enrolled, enrolment is not armed         how one is enrolled, and nothing else
//
// This is what is SHOWN. Who may do what is the node's to decide, on every
// request; a visitor who gets past this screen by other means gets pages
// whose every request the node refuses.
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
    wasCancelled,
} from "../lib/admin-login";
import { EnrollScreen, NotArmedScreen, Screen, SignInScreen } from "./screens";

const node = adminLogin();

/** What the admin pages know of the sign-in. */
interface AdminLoginContext {
    /** The node's word; nothing from a node without the routes. */
    state?: AdminLoginState;
    /** Signed in by passkey: "Sign out" is offered. */
    canSignOut: boolean;
    /** An admin by other means, with a passkey enrolled: "Sign in with your passkey" is offered. */
    canSignIn: boolean;
    /** An admin by other means, with none enrolled and enrolment armed: enrolling is offered. */
    canEnroll: boolean;
    signOut: () => Promise<void>;
    /** Asks for the passkey. Rejects with what to say; resolves `false` if the prompt was closed. */
    signIn: () => Promise<boolean>;
    /** Shows the enrolment screen in the place of the admin pages. */
    enroll: () => void;
}

const none: AdminLoginContext = {
    canSignOut: false,
    canSignIn: false,
    canEnroll: false,
    signOut: async () => undefined,
    signIn: async () => false,
    enroll: () => undefined,
};

const Context = createContext<AdminLoginContext>(none);

export const useAdminLogin = () => useContext(Context);

type Asked =
    | { status: "asking" }
    | { status: "failed"; why: string }
    | { status: "known"; state: AdminLoginState | undefined };

export const AdminLoginGate = ({ children }: { children: ReactNode }) => {
    const [asked, setAsked] = useState<Asked>({ status: "asking" });
    /** An admin by other means chose to enrol a passkey. */
    const [enrolling, setEnrolling] = useState(false);

    const refresh = useCallback(async () => {
        try {
            setAsked({ status: "known", state: await node.state() });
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
                      canSignIn: !state.signedIn && state.enrolled,
                      canEnroll:
                          !state.signedIn && !state.enrolled && state.armed,
                      signOut: async () => {
                          await node.signOut();
                          await refresh();
                      },
                      signIn: async () => {
                          try {
                              await node.signIn(navigator.credentials);
                          } catch (e) {
                              if (wasCancelled(e)) return false;
                              throw e;
                          }
                          await refresh();
                          return true;
                      },
                      enroll: () => setEnrolling(true),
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
    const done = () => {
        setEnrolling(false);
        return refresh();
    };

    if (state && (screen === "enroll" || (enrolling && context.canEnroll)))
        return (
            <EnrollScreen
                state={state}
                node={node}
                onDone={done}
                onBack={enrolling ? () => setEnrolling(false) : undefined}
            />
        );
    if (state && screen === "not-armed") return <NotArmedScreen state={state} />;
    if (state && screen === "sign-in")
        return <SignInScreen state={state} node={node} onDone={refresh} />;

    return <Context.Provider value={context}>{children}</Context.Provider>;
};
