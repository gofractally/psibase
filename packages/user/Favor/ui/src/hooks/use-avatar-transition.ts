import type { CSSProperties } from "react";
import { useViewTransitionState } from "react-router-dom";

import { accountHref } from "@/lib/account-groups";

/** Pairs an account's avatar in a list with the one on its detail page. */
const AVATAR_TRANSITION_NAME = "account-avatar";

/**
 * Style for an account's avatar so the browser morphs it between the accounts
 * list and that account's page. A transition name must be unique on the page,
 * so it is only set while a navigation to or from this account is running:
 * the row you clicked and the page you land on, and not the other rows.
 */
export function useAvatarTransitionStyle(
    account: string,
): CSSProperties | undefined {
    const active = useViewTransitionState(accountHref(account));
    return active ? { viewTransitionName: AVATAR_TRANSITION_NAME } : undefined;
}
