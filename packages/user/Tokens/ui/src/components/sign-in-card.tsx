import { Wallet } from "lucide-react";
import { useEffect } from "react";

import { account } from "@psibase/common-lib";

import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardDescription,
    CardFooter,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";

/** Whether this load of the page has asked the dock to sign somebody in. */
let asked = false;

/**
 * Shown in place of every page while nobody is signed in.
 *
 * IN THE DOCK (`inDock`: the page is not the top of its tab) SIGNING IN IS THE DOCK'S. The card asks the dock for
 * the sign-in round itself, with nobody's press (common-lib `account.signIn()`), once for a load of the page; it
 * has no button of its own and no word about where to sign in. At the wallet's own address it keeps its "Log in".
 */
export const SignInCard = ({ inDock = false }: { inDock?: boolean }) => {
    const { mutate: login, isPending } = useConnectAccount();

    useEffect(() => {
        if (!inDock || asked) return;
        asked = true;
        void account.signIn();
    }, [inDock]);

    return (
        <Card className="mx-auto mt-8 w-[350px]">
            <CardHeader>
                <div className="mx-auto">
                    <Wallet className="h-12 w-12" />
                </div>
                <CardTitle>Wallet</CardTitle>
                <CardDescription>
                    Hold, send and receive tokens, and create your own.
                </CardDescription>
                {!inDock && (
                    <CardDescription data-testid="sign-in-how">
                        Log in to continue
                    </CardDescription>
                )}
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
