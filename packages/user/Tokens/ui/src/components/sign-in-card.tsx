import { Wallet } from "lucide-react";

import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardDescription,
    CardFooter,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";

/**
 * Shown in place of every page while nobody is signed in.
 *
 * IN THE DOCK (`inDock`: the page is not the top of its tab) THE BAR OWNS SIGNING IN: the dock's account is every
 * app's, and its bar has the one "Sign in". So the card there has no button of its own and says where to sign in.
 * At the wallet's own address it keeps its "Log in".
 */
export const SignInCard = ({ inDock = false }: { inDock?: boolean }) => {
    const { mutate: login, isPending } = useConnectAccount();

    return (
        <Card className="mx-auto mt-8 w-full max-w-[350px]">
            <CardHeader>
                {!inDock && (
                    <div className="mx-auto">
                        <Wallet className="h-12 w-12" />
                    </div>
                )}
                <CardTitle>Manage your tokens</CardTitle>
                <CardDescription>
                    Hold, send and receive tokens, and create your own.
                </CardDescription>
                <CardDescription data-testid="sign-in-how">
                    {inDock ? "Sign in at the top right of this page to continue." : "Log in to continue"}
                </CardDescription>
            </CardHeader>
            {!inDock && (
                <CardFooter className="flex justify-end">
                    <Button disabled={isPending} onClick={() => login()}>
                        Log in
                    </Button>
                </CardFooter>
            )}
        </Card>
    );
};
