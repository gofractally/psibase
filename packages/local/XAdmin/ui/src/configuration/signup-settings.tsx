// SIGN-UP: how new people get an account on this network through this node
// (x-signup; gofractally/psibase#2532). The node makes an invitation for
// each visitor as one chain account, the sign-up account, and signs as it
// with a key that is in the node's vault and nowhere else. This tab shows
// that key and how the account stands with it, and holds the settings.
// Providers' client secrets are not here: they are set at Service secrets.
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";

import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";
import { Switch } from "@shared/shadcn/ui/switch";

import { useConfig } from "../hooks/use-config";
import { useProducerStanding } from "../hooks/use-producer-standing";
import {
    billingServiceQuery,
    useBillingService,
} from "../hooks/use-server-specs";
import { wasCancelled } from "../lib/admin-login";
import { whoBillsNow } from "../lib/billing";
import { openSignup } from "../lib/open-signup";
import { insteadOfBootstrap } from "../lib/producer-standing";
import {
    type SignupConfig,
    inviterStanding,
    signupAdmin,
} from "../lib/signup-admin";
import {
    GITHUB,
    GITHUB_SECRET,
    NOBODY_CAN_SIGN_UP,
    githubClientId,
    nobodyCanSignUp,
    withGithubClientId,
} from "../lib/signup-providers";
import { vaultAdmin } from "../lib/vault-admin";
import { AcceptToken, SignupBillingLines, SignupIntro } from "./billing-parts";
import {
    signupConfigKey,
    signupSecretsKey,
    vaultContentsKey,
} from "./service-secrets";

import { INVITER_WORDS, quietProps } from "@/lib/quiet";

const signup = signupAdmin();
const vault = vaultAdmin();
const inviterKey = ["x-signup", "inviter"] as const;

const words = (e: unknown) => (e instanceof Error ? e.message : String(e));

export const SignupSettingsContent = ({
    onServiceSecrets,
}: {
    /** Opens the Service secrets tab, where a provider's secret is set. */
    onServiceSecrets?: () => void;
}) => {
    const client = useQueryClient();
    const { data: view, error } = useQuery({
        queryKey: signupConfigKey,
        queryFn: () => signup.config(),
    });
    const { data: secrets } = useQuery({
        queryKey: signupSecretsKey,
        queryFn: () => signup.secrets(),
    });
    const { data: inviter } = useQuery({
        queryKey: inviterKey,
        queryFn: () => signup.inviter(),
        refetchInterval: 5000,
    });

    const { data: nodeConfig } = useConfig();
    // (After the producer's account is handed over, the node's vault no longer signs for it: no button then.)
    const { producer, standing: producerStanding } = useProducerStanding();
    const instead = insteadOfBootstrap(producerStanding, producer);
    // (`null`: the chain names no billing service. The account is then made with no fuel payment, and is given nothing.
    // Where the chain did not say, the error is shown under the key: `SignupBillingLines`.)
    const { data: bills, error: billsError } = useBillingService();
    const { data: contents } = useQuery({
        queryKey: vaultContentsKey,
        queryFn: () => vault.contents(),
    });
    const [fuel, setFuel] = useState("1000");
    const [balance, setBalance] = useState("100000");
    const [draft, setDraft] = useState<SignupConfig>();
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState("");
    useEffect(() => {
        if (view && !draft) setDraft(view);
    }, [view, draft]);

    if (error)
        return (
            <p className="text-muted-foreground text-sm" data-testid="signup-settings">
                The sign-up service did not answer ({words(error)}). It is the
                node package XSignup.
            </p>
        );
    if (!draft || !view) return null;

    const set = (change: Partial<SignupConfig>) =>
        setDraft({ ...draft, ...change });
    // (`done`: the words for when it is done; a function where they follow from what `what` found.)
    const run = async (
        what: () => Promise<void>,
        done: string | (() => string),
    ) => {
        setBusy(true);
        setSaid("");
        try {
            await what();
            setSaid(typeof done === "string" ? done : done());
            void client.invalidateQueries({ queryKey: signupConfigKey });
            void client.invalidateQueries({ queryKey: signupSecretsKey });
            void client.invalidateQueries({ queryKey: inviterKey });
        } catch (e) {
            setSaid(words(e));
        } finally {
            setBusy(false);
        }
    };
    const standing = inviter ? inviterStanding(inviter) : undefined;
    // Signing in with GitHub (src/lib/signup-providers.ts)
    const githubId = githubClientId(draft.providers);
    const githubSecret = secrets?.secrets.find((s) => s.name === GITHUB);
    // (The secret can be set before the id is saved: the vault's own list says so.)
    const githubSecretSet =
        githubSecret?.secret_set ??
        contents?.secrets.includes(GITHUB_SECRET) ??
        false;

    return (
        <div className="space-y-6" data-testid="signup-settings">
            <div>
                <h3 className="text-lg font-semibold tracking-tight">
                    Sign-up
                </h3>
                <SignupIntro bills={bills} />
            </div>

            {nobodyCanSignUp(view, secrets?.secrets) && (
                <div className="max-w-xl rounded-md border p-3 text-sm" role="status" data-testid="signup-no-provider">
                    <p>{NOBODY_CAN_SIGN_UP}</p>
                    <Button
                        type="button"
                        variant="link"
                        className="h-auto p-0"
                        data-testid="signup-no-provider-go"
                        onClick={() => {
                            const box = document.getElementById("signup-github-id");
                            box?.scrollIntoView({ block: "center" });
                            box?.focus();
                        }}
                    >
                        Set up &quot;Sign in with GitHub&quot;
                    </Button>
                </div>
            )}

            <div className="grid max-w-xl gap-1.5">
                <Label>This node&apos;s key for the sign-up account</Label>
                {inviter?.key ? (
                    <textarea
                        readOnly
                        rows={4}
                        data-testid="signup-key"
                        className="bg-muted rounded-md p-2 font-mono text-xs"
                        value={inviter.key}
                    />
                ) : (
                    <p className="text-sm" data-testid="signup-key-missing">
                        {inviter?.unavailable ?? "Asking the node."}
                    </p>
                )}
                <p className="text-muted-foreground text-xs">
                    The public half. The private half is in the node&apos;s
                    vault: it is unlocked by an admin&apos;s passkey and is
                    in no file.
                </p>
                {standing && (
                    <p
                        className="text-sm"
                        data-testid="signup-key-standing"
                        data-ok={standing.ok ? "yes" : "no"}
                    >
                        {standing.words}
                    </p>
                )}
                <SignupBillingLines
                    inviter={inviter}
                    bills={bills}
                    error={billsError}
                />
                {inviter?.key &&
                    (inviter.token != null ||
                        (bills === null && !inviter.ready)) && (
                    <div
                        className="grid gap-2 rounded-md border p-3"
                        data-testid="signup-open-on-chain"
                    >
                        <p className="text-sm font-medium">
                            {inviter.ready
                                ? "Give the account more to hand out"
                                : "Make the account on the chain"}
                        </p>
                        {instead ? (
                            <p className="text-sm" data-testid="signup-instead">
                                {instead}
                            </p>
                        ) : (
                            <>
                            <p className="text-muted-foreground text-xs">
                                Sent as your producer account
                                {nodeConfig?.producer
                                    ? ` (${nodeConfig.producer})`
                                    : ""}
                                {bills === null
                                    ? ". The node's vault signs for that account after you touch your passkey, once. This network has no billing service: the account is given no fuel and nothing to hand out."
                                    : ", which pays. The node's vault signs for that account after you touch your passkey: once to make the account and give it fuel, once to pay it."}
                            </p>
                            {bills !== null && (
                            <div className="grid grid-cols-2 gap-2">
                                <div className="grid gap-1">
                                    <Label htmlFor="signup-fund-fuel">Fuel</Label>
                                    <Input
                                        id="signup-fund-fuel"
                                        data-testid="signup-fund-fuel"
                                        value={fuel}
                                        disabled={inviter.ready}
                                        onChange={(e) => setFuel(e.target.value)}
                                    />
                                </div>
                                <div className="grid gap-1">
                                    <Label htmlFor="signup-fund-balance">
                                        To hand out
                                    </Label>
                                    <Input
                                        id="signup-fund-balance"
                                        data-testid="signup-fund-balance"
                                        value={balance}
                                        onChange={(e) =>
                                            setBalance(e.target.value)
                                        }
                                    />
                                </div>
                            </div>
                            )}
                            <div>
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={
                                        busy || !nodeConfig?.producer || !contents
                                    }
                                    data-testid="signup-open-chain"
                                    onClick={() => {
                                        // WHO BILLS IS ASKED AT THIS CLICK (src/lib/billing.ts, `whoBillsNow`), through the
                                        // page's one query of it: what is paid goes by that answer, which also takes the
                                        // place of the one this tab was drawn from (`bills`).
                                        let billing: string | null = null;
                                        void run(
                                            async () => {
                                                billing = await whoBillsNow(client, billingServiceQuery);
                                                await openSignup(billing, {
                                                    producer:
                                                        nodeConfig!.producer,
                                                    fuel,
                                                    balance,
                                                    passkeys:
                                                        navigator.credentials,
                                                    development:
                                                        contents!.development,
                                                    progress: setSaid,
                                                }).catch((e) => {
                                                    if (wasCancelled(e))
                                                        throw new Error(
                                                            "The passkey was not touched: nothing more was sent.",
                                                        );
                                                    throw e;
                                                });
                                            },
                                            () =>
                                                billing === null
                                                    ? "The sign-up account is made."
                                                    : "The sign-up account is made and paid.",
                                        );
                                    }}
                                >
                                    {inviter.ready ? "Pay the account" : "Open sign-up"}
                                </Button>
                            </div>
                            </>
                        )}
                    </div>
                )}
                {inviter?.ready && (
                    <AcceptToken
                        bills={bills}
                        busy={busy}
                        onAccept={() =>
                            void run(
                                () => signup.accept(),
                                "The account now accepts the network's token: what is sent to it lands in its balance.",
                            )
                        }
                    />
                )}
            </div>

            <div className="grid max-w-xl gap-4">
                <div className="flex items-center gap-3">
                    <Switch
                        id="signup-open"
                        data-testid="signup-open"
                        checked={draft.open}
                        onCheckedChange={(open) => set({ open })}
                    />
                    <Label htmlFor="signup-open">
                        New people can sign up here
                    </Label>
                </div>
                <div className="grid gap-1.5">
                    <Label htmlFor="signup-inviter">Sign-up account</Label>
                    <Input
                        data-testid="signup-inviter"
                        value={draft.inviter}
                        onChange={(e) => set({ inviter: e.target.value })}
                        {...quietProps(INVITER_WORDS)}
                    />
                </div>
                <div className="grid gap-1.5">
                    <Label htmlFor="signup-gift">
                        Gift to each new account
                    </Label>
                    <Input
                        id="signup-gift"
                        data-testid="signup-gift"
                        value={draft.gift}
                        onChange={(e) => set({ gift: e.target.value })}
                    />
                </div>
                <div className="grid gap-1.5">
                    <Label htmlFor="signup-per-day">
                        Most invitations in a day
                    </Label>
                    <Input
                        id="signup-per-day"
                        type="number"
                        value={draft.max_per_day}
                        onChange={(e) =>
                            set({ max_per_day: Number(e.target.value) })
                        }
                    />
                </div>
                <div
                    className="grid gap-2 rounded-md border p-3"
                    data-testid="signup-github"
                >
                    <p className="text-sm font-medium">Sign in with GitHub</p>
                    <p className="text-muted-foreground text-xs">
                        A visitor shows that they are a person by signing
                        in at GitHub. It takes an OAuth app at GitHub: its
                        client ID goes here, its client secret into this
                        node&apos;s vault. GitHub is offered to visitors
                        once both are set.
                    </p>
                    <div className="grid gap-1.5">
                        <Label htmlFor="signup-github-id">
                            GitHub client ID
                        </Label>
                        <Input
                            id="signup-github-id"
                            data-testid="signup-github-id"
                            autoComplete="off"
                            spellCheck={false}
                            value={githubId}
                            onChange={(e) =>
                                set({
                                    providers: withGithubClientId(
                                        draft.providers,
                                        e.target.value,
                                    ),
                                })
                            }
                        />
                        <p className="text-muted-foreground text-xs">
                            Empty: this node does not offer GitHub. Saved
                            with the other settings below.
                        </p>
                    </div>
                    {view.oauth_callback && (
                        <div className="grid gap-1.5">
                            <Label htmlFor="signup-github-callback">
                                Authorization callback URL to register at
                                GitHub
                            </Label>
                            <Input
                                id="signup-github-callback"
                                data-testid="signup-github-callback"
                                readOnly
                                className="font-mono text-xs"
                                value={view.oauth_callback}
                                onFocus={(e) => e.target.select()}
                            />
                        </div>
                    )}
                    <p
                        className="text-sm"
                        data-testid="signup-github-secret"
                        data-set={githubSecretSet ? "yes" : "no"}
                    >
                        {githubSecretSet
                            ? "Client secret: set."
                            : `Client secret: not set. Set it under Service secrets as ${GITHUB_SECRET}.`}
                    </p>
                    {onServiceSecrets && (
                        <div>
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                data-testid="signup-github-to-secrets"
                                onClick={onServiceSecrets}
                            >
                                Go to Service secrets
                            </Button>
                        </div>
                    )}
                </div>
                <div className="flex items-center gap-3">
                    <Switch
                        id="signup-dev"
                        data-testid="signup-dev-provider"
                        checked={draft.dev_provider}
                        onCheckedChange={(dev_provider) =>
                            set({ dev_provider })
                        }
                    />
                    <Label htmlFor="signup-dev">
                        Development sign-in: anybody is let in, nothing is
                        checked. Never on a public node.
                    </Label>
                </div>
                {draft.dev_provider &&
                    githubId !== "" &&
                    contents &&
                    !contents.development && (
                        <p
                            className="text-destructive text-sm"
                            data-testid="signup-dev-warning"
                        >
                            Development sign-in lets anyone in without an
                            identity check: turn it off on a public node.
                        </p>
                    )}
                {secrets && secrets.secrets.length > 0 && (
                    <ul className="text-sm" data-testid="signup-providers">
                        {secrets.secrets.map((p) => (
                            <li key={p.name}>
                                {p.name}:{" "}
                                {p.secret_set
                                    ? "its secret is set"
                                    : `not offered: set its secret, ${p.label}, at Service secrets`}
                            </li>
                        ))}
                    </ul>
                )}
                <div>
                    <Button
                        type="button"
                        disabled={busy}
                        data-testid="signup-save"
                        onClick={() =>
                            void run(
                                () => signup.save(draft),
                                "Saved.",
                            )
                        }
                    >
                        Save sign-up settings
                    </Button>
                </div>
                {said && (
                    <p className="text-sm" data-testid="signup-said">
                        {said}
                    </p>
                )}
            </div>
        </div>
    );
};
