// EXPLORER'S SEARCH TAKES AN ACCOUNT (among other things) AND IS NOBODY'S SIGN-IN. What such a field says to a
// browser is the library's (common-lib `quiet-field.ts`), and the field is left as the search closes and as the
// place changes.
import { type FieldWords, leaveField, quietProps } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";

export { leaveField, quietProps };

/** The search: examples of what is typed (a block's number, somebody, a block's id, a key). */
export const SEARCH_WORDS: FieldWords = { example: "1024, alice, a block ID or a public key" };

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
