import { Wallet } from "lucide-react";

import { Said } from "@/components/said";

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
 * What the wallet says to a visitor it knows nobody of. The page's own
 * copy of the client plugin's sentence (`show::NOT_SIGNED_IN`): a
 * visitor's page does not start the plugin to be told it. The shared
 * cases hold this to the plugin's text (src/view-cases.test.tsx).
 */
export const NOT_SIGNED_IN = "Sign in to see what you hold.";

/**
 * In place of every page while the wallet cannot be shown as the account
 * the page is signed in as: the plugin's host runs as another account or
 * as nobody, and asking both again did not settle it. It says so and
 * offers the way out. (The page owner's words.) Never drawn while either
 * side is still being asked: see `standing` in ./layout.tsx.
 */
export const notConfirmed = (user: string) =>
    `Your wallet could not be opened as @${user} here. Sign in again to continue.`;

export const NotConfirmed = ({ user }: { user: string }) => {
    const { mutate: login, isPending } = useConnectAccount();
    return (
        <Card className="mx-auto mt-8 w-[350px]" data-testid="not-confirmed">
            <CardHeader>
                <div className="mx-auto">
                    <Wallet className="h-12 w-12" />
                </div>
                <CardTitle>Wallet</CardTitle>
                <CardDescription>
                    <Said text={notConfirmed(user)} names={[user]} />
                </CardDescription>
            </CardHeader>
            <CardFooter className="flex justify-end">
                <Button disabled={isPending} onClick={() => login()}>
                    Sign in again
                </Button>
            </CardFooter>
        </Card>
    );
};

/**
 * Shown in place of every page while nobody is signed in. `said`: what
 * the wallet says to a visitor it knows nobody of.
 */
export const SignInCard = ({ said }: { said?: string }) => {
    const { mutate: login, isPending } = useConnectAccount();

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
                {said && (
                    <CardDescription data-testid="signed-out">
                        {said}
                    </CardDescription>
                )}
                <CardDescription>Log in to continue</CardDescription>
            </CardHeader>
            <CardFooter className="flex justify-end">
                <Button disabled={isPending} onClick={() => login()}>
                    Log in
                </Button>
            </CardFooter>
        </Card>
    );
};
