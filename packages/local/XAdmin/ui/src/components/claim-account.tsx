import { CircleCheck, ExternalLink, KeyRound } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { siblingUrl } from "@psibase/common-lib";

import { useAdminLogin } from "@/admin-login/gate";
import { chainStanding, serviceGraphql } from "@/hooks/use-claimable";
import { adminFetch } from "@/lib/admin-fetch";
import { chain } from "@/lib/chain-endpoints";
import {
    ALREADY_CLAIMED,
    type ClaimRun,
    type ClaimView,
    type Handed,
    claimDesk,
    claimRun,
    claimedWith,
    signClaim,
    touch,
    vaultClaimUrl,
} from "@/lib/claim-account";
import { holdReload } from "@/lib/new-build-page";

import { Button } from "@shared/shadcn/ui/button";
import {
    Card,
    CardContent,
    CardDescription,
    CardFooter,
    CardHeader,
    CardTitle,
} from "@shared/shadcn/ui/card";

import { BootFailure } from "./boot-failure";

const ownFetch = (address: string, init?: RequestInit) => fetch(address, init);
const chainFetch = (address: string, init?: RequestInit) =>
    adminFetch(address, init as never);

const doing: Record<"touch" | "signing" | "pushing", string> = {
    touch: "Waiting for this node's admin passkey.",
    signing: "The node's vault is signing the claim.",
    pushing: "Sending the claim to the chain and waiting for its block.",
};

interface Props {
    /** The producer's account, which the boot left with no key of its own. */
    account: string;
    /** After a boot in this tab: the packages it installed. */
    installed?: string[];
    /** Where "Admin Dashboard" goes. */
    onDashboard: () => void;
}

/**
 * THE STEP "CLAIM YOUR ACCOUNT" (src/lib/claim-account.ts;
 * gofractally/psibase#2529): after the boot, and whenever an admin opens
 * these pages on a node whose producer's account nobody has claimed. The
 * chain's Vault is opened in a window of its own, from a press; it hands
 * back the account's two public keys; one touch of the admin's passkey has
 * the node sign the claim; this page pushes it and says what came of it.
 */
export const ClaimAccount = ({ account, installed, onDashboard }: Props) => {
    const vaultOrigin = useMemo(() => siblingUrl(null, "vault"), []);
    const vaultHost = useMemo(() => new URL(vaultOrigin).host, [vaultOrigin]);
    const network = vaultHost.replace(/^vault\./, "").replace(/:\d+$/, "");
    const opened = useRef<Window | null>(null);
    const run = useRef<ClaimRun>(undefined);
    const [wasOpened, setWasOpened] = useState(false);
    const [handed, setHanded] = useState<Handed>();
    const [view, setView] = useState<ClaimView>({ phase: "ready" });
    const [vaultSaid, setVaultSaid] = useState("");
    // A test node (`psinode --insecure-test-mode`): no admin passkey, and
    // its vault asks no touch (src/lib/claim-account.ts).
    const { vault } = useAdminLogin();
    const testNode = !!vault && vault !== "absent" && vault.development;
    const isTestNode = useRef(testNode);
    isTestNode.current = testNode;

    // The page is not reloaded for a new build of itself while a claim is under way.
    useEffect(() => holdReload(), []);

    const desk = useMemo(
        () =>
            claimDesk({
                account,
                vaultOrigin,
                opened: () => opened.current,
                standing: () => chainStanding(account),
                onHanded: (keys) => {
                    setVaultSaid("");
                    setHanded((before) => {
                        const same =
                            before &&
                            before.owner.key === keys.owner.key &&
                            before.active.key === keys.active.key;
                        // The same keys again (the Vault's window asked once more): the claim under way goes on.
                        if (same && run.current) return before;
                        run.current = claimRun(
                            keys,
                            {
                                touch: async () =>
                                    isTestNode.current
                                        ? undefined
                                        : touch(ownFetch, navigator.credentials),
                                sign: (h, touched) =>
                                    signClaim(ownFetch, h, touched),
                                push: (bytes) =>
                                    chain.pushArrayBufferTransactionToBlock(
                                        bytes.buffer as ArrayBuffer,
                                    ),
                                standing: () => chainStanding(account),
                                claimedWith: (h) =>
                                    claimedWith(chainFetch, serviceGraphql, h),
                                now: () => performance.now(),
                            },
                            setView,
                        );
                        setView({ phase: "ready" });
                        return keys;
                    });
                },
                onTold: (what, code) => {
                    if (what === "failed")
                        setVaultSaid(
                            code === "claimed"
                                ? ALREADY_CLAIMED
                                : code === "held-here"
                                  ? `@${account} is already in this browser's Vault.`
                                  : "The Vault's window made nothing. Open it again to start over.",
                        );
                },
            }),
        [account, vaultOrigin],
    );

    useEffect(() => {
        const heard = (event: MessageEvent) => desk.onMessage(event);
        window.addEventListener("message", heard);
        return () => window.removeEventListener("message", heard);
    }, [desk]);

    /** From a press: a window of its own for the chain's Vault, which must be able to answer this one (no `noopener`). */
    const openVault = () => {
        setVaultSaid("");
        opened.current = window.open(
            vaultClaimUrl(vaultOrigin, account),
            "psibase-claim",
        );
        setWasOpened(true);
    };

    const confirm = useCallback(async () => {
        const after = await run.current?.confirm();
        if (after?.phase === "done") desk.settle({ claimed: true });
        else if (after?.phase === "already")
            desk.settle({ claimed: false, words: ALREADY_CLAIMED });
    }, [desk]);

    if (view.phase === "failed")
        return (
            <BootFailure
                step={view.step}
                words={view.words}
                lines={view.lines}
                note={`@${account} is not claimed yet. Nothing is lost: the keys made in the Vault's window are kept there, and Try again goes on with them. Keep the Vault's window open.`}
                onTryAgain={() => void confirm()}
            />
        );

    const done = view.phase === "done";
    const already = view.phase === "already";

    return (
        <div className="flex h-full items-center">
            <Card
                className="mx-auto mt-4 w-full max-w-xl"
                data-testid="claim-account"
                data-phase={
                    done
                        ? "done"
                        : already
                          ? "already"
                          : view.phase === "working"
                            ? "working"
                            : handed
                              ? "handed"
                              : wasOpened
                                ? "vault-open"
                                : "start"
                }
            >
                <CardHeader>
                    <CardTitle className="flex items-center gap-2">
                        {done ? (
                            <CircleCheck className="h-5 w-5" />
                        ) : (
                            <KeyRound className="h-5 w-5" />
                        )}
                        <span data-testid="claim-title">
                            {done
                                ? `@${account} is yours`
                                : already
                                  ? ALREADY_CLAIMED
                                  : "Claim your account"}
                        </span>
                    </CardTitle>
                    {!done && !already && (
                        <CardDescription data-testid="claim-unclaimed">
                            The chain is running, and @{account} exists on it,
                            unclaimed: it has no key of its own, so nobody can
                            sign in as @{account} yet.
                        </CardDescription>
                    )}
                </CardHeader>
                <CardContent className="space-y-3 text-sm">
                    {done && (
                        <>
                            <p data-testid="claim-done">
                                @{account} now has the keys of the passkey you
                                made in the Vault, and nothing else can sign
                                for it. The Vault's window has signed you in
                                and is taking you to Home.
                            </p>
                            {installed && installed.length > 0 && (
                                <p
                                    className="text-muted-foreground"
                                    data-testid="boot-installed"
                                >
                                    Installed, all {installed.length}{" "}
                                    packages: {installed.join(", ")}. None
                                    failed and none was skipped. More can be
                                    installed from the Packages page.
                                </p>
                            )}
                        </>
                    )}
                    {already && (
                        <p data-testid="claim-already">
                            @{account} has keys of its own, and they are not
                            the ones made in the Vault's window just now.
                            Whoever claimed it signs in with their passkey.
                            The passkey just made opens nothing and can be
                            deleted.
                        </p>
                    )}
                    {!done && !already && view.phase !== "working" && (
                        <>
                            <p data-testid="claim-two-passkeys">
                                {testNode && (
                                    <strong data-testid="claim-test-node">
                                        Development mode: this is a test node,
                                        with no admin passkey; its keys
                                        protect nothing.{" "}
                                    </strong>
                                )}
                                This takes two passkeys, for two different
                                things. The one you made for this node is its
                                admin passkey: it unlocks this machine's keys.
                                The one you make now, in the Vault of{" "}
                                {network}, is your account on the network:
                                you sign in to apps with it, from any device,
                                whichever node you use. They are separate so
                                that running this node and being @{account}{" "}
                                can change hands separately.
                            </p>
                            {!handed && (
                                <p data-testid="claim-how">
                                    {wasOpened
                                        ? `The Vault is open in another window (${vaultHost}). Make your account passkey there; this page goes on when the Vault hands back @${account}'s two public keys.`
                                        : `Open the Vault. It makes your account passkey and hands this page @${account}'s two public keys, nothing private. Then one touch of this node's admin passkey has the node sign the one transaction that gives @${account} those keys.`}
                                </p>
                            )}
                            {handed && (
                                <p data-testid="claim-handed">
                                    The Vault made the keys for @{account}{" "}
                                    and handed over the two public ones.{" "}
                                    {testNode
                                        ? "This is a test node (development mode): it has no admin passkey, so nothing is touched here."
                                        : "Confirm with this node's admin passkey:"}{" "}
                                    The node signs the transaction that gives
                                    @{account} those keys, and this page
                                    sends it.
                                </p>
                            )}
                            {vaultSaid && (
                                <p
                                    className="text-destructive"
                                    role="alert"
                                    data-testid="claim-vault-said"
                                >
                                    {vaultSaid}
                                </p>
                            )}
                        </>
                    )}
                    {view.phase === "working" && (
                        <p role="status" data-testid="claim-working">
                            {doing[view.doing]}
                        </p>
                    )}
                </CardContent>
                <CardFooter className="flex flex-wrap gap-2">
                    {!done && !already && view.phase !== "working" && (
                        <>
                            {handed && (
                                <Button
                                    onClick={() => void confirm()}
                                    data-testid="claim-confirm"
                                >
                                    {testNode
                                        ? `Claim @${account} (test node: no passkey)`
                                        : "Confirm with the admin passkey"}
                                </Button>
                            )}
                            <Button
                                variant={handed ? "outline" : "default"}
                                onClick={openVault}
                                data-testid="claim-open-vault"
                            >
                                <ExternalLink className="h-4 w-4" />
                                {wasOpened
                                    ? "Open the Vault again"
                                    : "Open the Vault"}
                            </Button>
                        </>
                    )}
                    {(done || already) && (
                        <Button asChild variant="link">
                            <a
                                href={siblingUrl(null, "home")}
                                data-testid="claim-home"
                            >
                                Home
                            </a>
                        </Button>
                    )}
                    {view.phase !== "working" && (
                        <Button
                            variant="link"
                            onClick={onDashboard}
                            data-testid="claim-dashboard"
                        >
                            {done || already
                                ? "Admin Dashboard"
                                : "Not now: Admin Dashboard"}
                        </Button>
                    )}
                </CardFooter>
            </Card>
        </div>
    );
};
