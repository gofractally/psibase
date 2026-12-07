import { Link, useLocation } from "react-router-dom";

import { FormScreen } from "@/components/screen";

import { useWallet } from "@/hooks/use-wallet";

import { CopyButton } from "@shared/components/copy-button";

/**
 * Being sent tokens takes nothing but the account's name: this shows it,
 * to copy and give to the sender.
 */
export const Receive = () => {
    const { user } = useWallet();
    const location = useLocation();
    return (
        <FormScreen
            title="Receive"
            lede="Anyone who knows your account name can send you tokens."
        >
            <div className="bg-muted flex items-center justify-between rounded-2xl px-4 py-3">
                <span className="font-mono text-lg" data-testid="my-account">
                    {user}
                </span>
                <CopyButton text={user} ariaLabel="Copy your account name" />
            </div>
            <p className="text-muted-foreground text-sm">
                What you are sent waits until you accept it, unless you have
                chosen, under that token's details, to accept the token
                automatically. It shows on your wallet as soon as it is sent.
            </p>
            <p className="text-sm">
                To ask for a particular amount,{" "}
                <Link
                    to="/request"
                    state={location.state}
                    className="font-semibold underline underline-offset-2"
                >
                    make a request link
                </Link>
                .
            </p>
        </FormScreen>
    );
};
