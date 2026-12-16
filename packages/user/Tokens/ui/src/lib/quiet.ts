// THE WALLET'S FIELDS THAT TAKE SOMEBODY'S NAME AND ARE NOBODY'S SIGN-IN (Send's "To"), and leaving a field as the
// view changes. What such a field says to a browser is the library's (common-lib `quiet-field.ts`): Safari drew its
// list of saved accounts over "To" while the placeholder said "Account name, or name@network", though the field
// had `autocomplete="off"`; and the list stayed over the next view, because the field was still focused.
import { type FieldWords, leaveField, quietProps } from "../../../../CommonApi/common/packages/common-lib/src/quiet-field";

export { leaveField, quietProps };

/** Send's "To": an example of what is typed, and the id its label points at. */
export const TO_WORDS: FieldWords = { example: "alice or alice@network", id: "send-to" };

/** What is said above "To" before anything is wrong with it. */
export const TO_HINT = "Who gets it. For someone on another network, add @ and the network.";

/** What a router says of itself, as far as a view change goes. */
export type ViewState = { location: { key: string }; navigation: { state: string } };

/**
 * A listener for the router (`router.subscribe`): `leave` is called as a navigation starts and again when the
 * place has changed, and never while the person stays where they are (a list read again changes no place).
 */
export const leavingOnViewChange = (leave: () => void = () => void leaveField()) => {
    let at: string | undefined;
    return (state: ViewState) => {
        if (state.navigation.state !== "idle" || (at !== undefined && state.location.key !== at)) leave();
        at = state.location.key;
    };
};
