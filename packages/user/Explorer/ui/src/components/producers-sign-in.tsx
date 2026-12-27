import { LogIn, UserRound } from "lucide-react";

import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { Button } from "@shared/shadcn/ui/button";

import { EmptyState } from "./empty-state";

/**
 * Where a list of producers would be, for a visitor who is not signed in:
 * why it is not there, and the way in. (The way in is the account menu's
 * own "Sign in": to the sign-in app and back to this page.)
 */
export const ProducersSignIn = ({ className }: { className?: string }) => {
    const { mutate: signIn, isPending, error } = useConnectAccount();
    return (
        <EmptyState
            icon={UserRound}
            className={className}
            detail={error?.message}
        >
            <p>
                Sign in to see who runs this network. The list of producers
                is given only to an account that is signed in.
            </p>
            <Button
                size="sm"
                className="mt-3"
                disabled={isPending}
                onClick={() =>
                    signIn({
                        enabled: true,
                        returnPath: `${window.location.pathname}${window.location.search}${window.location.hash}`,
                    })
                }
            >
                <LogIn />
                Sign in
            </Button>
        </EmptyState>
    );
};
