// ESCROW'S FIELD THAT TAKES AN ACCOUNT'S NAME AND IS NOBODY'S SIGN-IN: a new deal's seller. What such a field says
// to a browser is the library's (common-lib `quiet-field.ts`), and the field is left as the view changes.
import { type FieldWords, leaveField, quietProps } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";

export { leaveField, quietProps };

/** A new deal's "Seller" (its label points at the id). */
export const SELLER_WORDS: FieldWords = { example: "alice", id: "seller" };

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
