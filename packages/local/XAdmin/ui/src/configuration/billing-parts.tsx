// WHAT THE CONFIGURATION TABS SHOW OF WHO BILLS (src/lib/billing.ts), as parts
// that are handed what was asked and draw it. The tabs ask, with their hooks;
// nothing here asks the node. The unit tests draw these parts
// (test/billing-shown.test.mjs).
//
// AN ASK THAT FAILED IS SAID IN WORDS, in one paragraph where its answer would
// have stood: a tab that is only emptier tells nobody the chain was not read.
//
// WHAT IS ABOUT A TOKEN IS SHOWN ONLY WHERE A BILLING SERVICE IS NAMED. Where
// the chain names none there is no token to hold, to accept or to hand out;
// where it has not said yet, nothing is claimed either way.
import { Button } from "@shared/shadcn/ui/button";
import { Skeleton } from "@shared/shadcn/ui/skeleton";

import {
    NO_BILLING_SERVICE,
    type NodeSpecs,
    billsAskFailed,
    signupIntro,
    specsAskFailed,
} from "@/lib/billing";
import type { InviterInfo } from "@/lib/signup-admin";

/** Who bills, as `useBillingService` gives it: the account, `null` for none, `undefined` while the chain has not said. */
export type Bills = string | null | undefined;

const humanFriendly = (
    value: number,
    baseUnit: string,
    decimals: number = 0,
): string => {
    if (value >= 1e15) {
        return `${(value / 1e15).toFixed(decimals)} P${baseUnit}`;
    }
    if (value >= 1e12) {
        return `${(value / 1e12).toFixed(decimals)} T${baseUnit}`;
    }
    if (value >= 1e9) {
        return `${(value / 1e9).toFixed(decimals)} G${baseUnit}`;
    }
    if (value >= 1e6) {
        return `${(value / 1e6).toFixed(decimals)} M${baseUnit}`;
    }
    if (value >= 1e3) {
        return `${(value / 1e3).toFixed(decimals)} K${baseUnit}`;
    }
    return `${Math.round(value)} ${baseUnit}`;
};

/**
 * The Node Specs tab's panel. `answered`: what `useServerSpecs` read, if it
 * read anything; `error`: why it did not. An error is said in one paragraph;
 * the three figures are not drawn as "N/A" in its place.
 */
export const NodeSpecsBody = ({
    chainReady,
    loading,
    answered,
    error,
}: {
    chainReady: boolean;
    loading: boolean;
    answered: NodeSpecs | undefined;
    error: unknown;
}) => {
    const specs = answered && answered.billing !== null ? answered : undefined;
    const failed = error != null;
    const ramBytes = specs?.recommendedMinMemoryBytes;

    return (
        <div className="space-y-4">
            <div className="space-y-4 rounded-lg border p-4">
                {!chainReady ? (
                    <p className="text-muted-foreground text-sm">
                        Required specs depend on the network. They appear after
                        this node is part of one.
                    </p>
                ) : loading ? (
                    <div className="space-y-3">
                        <Skeleton className="h-6 w-32" />
                        <Skeleton className="h-6 w-32" />
                        <Skeleton className="h-6 w-32" />
                    </div>
                ) : (
                    <>
                        {failed && (
                            <p
                                className="text-destructive text-sm"
                                role="alert"
                                data-testid="node-specs-error"
                            >
                                {specsAskFailed(error)}
                            </p>
                        )}
                        {answered?.billing === null && (
                            // (Where the network has no billing service there are no figures: one sentence says so.)
                            <p
                                className="text-muted-foreground text-sm"
                                data-testid="node-specs-no-billing"
                            >
                                {NO_BILLING_SERVICE}
                            </p>
                        )}
                        {answered?.billing !== null && (specs || !failed) && (
                            <>
                                <div className="flex items-center justify-between">
                                    <span className="text-sm font-medium">
                                        Bandwidth:
                                    </span>
                                    <span className="text-sm">
                                        {specs
                                            ? humanFriendly(
                                                  specs.bandwidthBps,
                                                  "bps",
                                                  1,
                                              )
                                            : "N/A"}
                                    </span>
                                </div>
                                <div className="flex items-center justify-between">
                                    <span className="text-sm font-medium">
                                        Storage:
                                    </span>
                                    <span className="text-sm">
                                        {specs
                                            ? humanFriendly(
                                                  specs.storageBytes,
                                                  "B",
                                              )
                                            : "N/A"}
                                    </span>
                                </div>
                                <div className="flex items-center justify-between">
                                    <span className="text-sm font-medium">
                                        RAM:
                                    </span>
                                    <span className="text-sm">
                                        {ramBytes
                                            ? humanFriendly(ramBytes, "B")
                                            : "N/A"}
                                    </span>
                                </div>
                            </>
                        )}
                    </>
                )}
            </div>
        </div>
    );
};

/** The Sign-up tab's first sentence: what the node does, and who pays for it. */
export const SignupIntro = ({ bills }: { bills: Bills }) => (
    <p className="text-muted-foreground text-sm" data-testid="signup-intro">
        {signupIntro(bills)}
    </p>
);

/**
 * Under the sign-up account's key: why who bills could not be read, where it
 * could not; and, once the account is made, what it holds and how many
 * invitations it made. What it holds is said only where a billing service is
 * named.
 */
export const SignupBillingLines = ({
    inviter,
    bills,
    error,
}: {
    inviter: InviterInfo | undefined;
    bills: Bills;
    error: unknown;
}) => (
    <>
        {error != null && (
            <p
                className="text-destructive text-sm"
                role="alert"
                data-testid="signup-billing-error"
            >
                {billsAskFailed(error)}
            </p>
        )}
        {inviter?.ready && (
            <p className="text-muted-foreground text-sm" data-testid="signup-funds">
                {typeof bills === "string" &&
                    (inviter.balance != null
                        ? `It holds ${inviter.balance} ${inviter.unit ?? ""} and ${inviter.fuel ?? "0"} of fuel: enough for ${inviter.covers ?? 0} more invitations. `
                        : "It holds nothing that this node can read yet. ")}
                {inviter.made_today} made today, {String(inviter.made_total)} in
                all.
            </p>
        )}
    </>
);

/** The button that has the sign-up account accept the network's token: only where a billing service is named. */
export const AcceptToken = ({
    bills,
    busy,
    onAccept,
}: {
    bills: Bills;
    busy: boolean;
    onAccept: () => void;
}) =>
    typeof bills === "string" ? (
        <div>
            <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={busy}
                data-testid="signup-accept"
                onClick={onAccept}
            >
                Accept the network&apos;s token
            </Button>
        </div>
    ) : null;
