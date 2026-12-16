// CONFIG'S FIELDS THAT TAKE AN ACCOUNT'S NAME AND ARE NOBODY'S SIGN-IN: the search of accounts to freeze, who the
// billing fees are paid to, a resource provider's payment app. What such a field says to a browser is the library's
// (common-lib `quiet-field.ts`), and a field is left as the place changes.
import { type FieldWords, leaveField, quietProps } from "@psibase/common-lib";

export { type FieldWords, leaveField, quietProps };

/** Freeze accounts: the search by the first letters of an account. */
export const FREEZE_SEARCH_WORDS: FieldWords = { example: "ali", id: "freeze-search" };
/** Resource providers: the payment app (its label points at the id). */
export const PAYMENT_APP_WORDS: FieldWords = { example: "x-portal", id: "resource-provider-app" };
/** Billing: who the fees are paid to (the field is this page's `FieldAccountQuiet`, not the shared sign-in field). */
export const FEES_PAID_TO_WORDS: FieldWords = { example: "alice" };
/** A form field that is not an account's (the network's own name): it carries no `name` for a manager to read. */
export const NO_NAME = { name: undefined } as const;

/** What a router says of itself, as far as a view change goes. */
export type ViewState = { location: { key: string }; navigation: { state: string } };

/**
 * A listener for the router (`router.subscribe`): `leave` is called as a navigation starts and again when the
 * place has changed, and never while the person stays where they are. (As the wallet's: Tokens/ui/src/lib/quiet.ts.)
 */
export const leavingOnViewChange = (leave: () => void = () => void leaveField()) => {
    let at: string | undefined;
    return (state: ViewState) => {
        if (state.navigation.state !== "idle" || (at !== undefined && state.location.key !== at)) leave();
        at = state.location.key;
    };
};
