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
 * Shown in place of every page while nobody is signed in. `said`: what
 * the wallet's plugin says to a visitor it knows nobody of.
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
