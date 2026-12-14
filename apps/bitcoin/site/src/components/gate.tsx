import { KeyRound, LockKeyhole, ShieldCheck } from "lucide-react";
import type { ReactNode } from "react";

import { account } from "@psibase/common-lib";

import { toVaultPage } from "@/slots";

import { useWallet } from "@/hooks/use-wallet";

import { Skeleton } from "@shared/shadcn/ui/skeleton";

import { Notice, PrimaryButton } from "./ui";

const Card = ({
    icon,
    title,
    children,
    action,
}: {
    icon: ReactNode;
    title: string;
    children: ReactNode;
    action: ReactNode;
}) => (
    <div className="mx-auto flex w-full max-w-md flex-1 flex-col items-center justify-center px-6 py-16 text-center">
        <div className="mb-6 flex size-16 items-center justify-center rounded-3xl bg-[var(--net)]/15 text-[var(--net)]">
            {icon}
        </div>
        <h1 className="text-2xl font-bold tracking-tight">{title}</h1>
        <div className="text-muted-foreground mt-3 space-y-3 text-[15px] leading-relaxed">
            {children}
        </div>
        <div className="mt-8 w-full max-w-xs">{action}</div>
    </div>
);

const KeysNote = () => (
    <p>
        Your keys are kept in your vault, a separate app that signs for you.
        They never reach this wallet.
    </p>
);

/**
 * What stands in place of the wallet until its keys can be used: sign in,
 * create the vault, or unlock it. Returns null when the wallet can be shown.
 */
export const Gate = (): ReactNode => {
    const { status, statusError } = useWallet();

    if (statusError)
        return (
            <div className="mx-auto w-full max-w-md px-6 py-16">
                <Notice tone="error" title="The wallet could not reach its keys">
                    {statusError.message}
                </Notice>
            </div>
        );
    if (!status)
        return (
            <div className="mx-auto w-full max-w-md space-y-4 px-6 py-16" aria-busy>
                <Skeleton className="mx-auto size-16 rounded-3xl" />
                <Skeleton className="mx-auto h-7 w-56" />
                <Skeleton className="h-16 w-full" />
            </div>
        );

    // (The vault's page is at the top of a tab only: from the dock's frame the way there is slots.tsx `toVaultPage`.)
    const unlock = () => void toVaultPage((returnTo) => status.unlockUrl(returnTo));

    if (!status.account)
        return (
            <Card
                icon={<ShieldCheck className="size-8" />}
                title="Your Bitcoin wallet"
                action={
                    // A link, so that it can be opened in another tab; a
                    // press goes by the library, which takes the round
                    // what it needs on the way (common-lib `account`).
                    <PrimaryButton asChild className="w-full">
                        <a
                            href={account.links.signIn()}
                            onClick={(event) => {
                                if (event.metaKey || event.ctrlKey || event.shiftKey || event.button !== 0) return;
                                event.preventDefault();
                                void account.signIn();
                            }}
                        >
                            Sign in
                        </a>
                    </PrimaryButton>
                }
            >
                <p>Hold, receive and send bitcoin that only you control.</p>
                <KeysNote />
            </Card>
        );
    if (!status.exists)
        return (
            <Card
                icon={<KeyRound className="size-8" />}
                title="Set up your wallet"
                action={
                    <PrimaryButton className="w-full" onClick={unlock}>
                        Continue with your passkey
                    </PrimaryButton>
                }
            >
                <p>
                    Your passkey makes the vault that keeps this wallet's
                    keys on this device. You will come straight back here.
                </p>
                <KeysNote />
            </Card>
        );
    if (!status.unlocked)
        return (
            <Card
                icon={<LockKeyhole className="size-8" />}
                title="Unlock your vault"
                action={
                    <PrimaryButton className="w-full" onClick={unlock}>
                        Unlock with your passkey
                    </PrimaryButton>
                }
            >
                <p>
                    Your wallet is locked. Unlock the vault to see your
                    balance and to send.
                </p>
                <KeysNote />
            </Card>
        );
    return null;
};

/** Whether the keys can be used now. */
export const useUnlocked = () => {
    const { status } = useWallet();
    return Boolean(status?.account && status.exists && status.unlocked);
};
