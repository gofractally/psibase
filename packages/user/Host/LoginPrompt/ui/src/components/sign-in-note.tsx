import type { SignIn } from "../hooks/use-sign-in";
import { NOT_SIGNED_IN } from "../lib/failure";
import { FailureNote } from "./failure-note";

/**
 * What the prompt's sign-in has to say (hooks/use-sign-in.ts), for each of its three roads. Nothing while there is
 * nothing to say.
 *
 * - The sign-in did not happen: the sentence and the reason. What was pressed is there to press again.
 */
export const SignInNote = ({ signIn }: { signIn: SignIn }) => {
    if (signIn.notSignedIn)
        return (
            <FailureNote
                sentence={NOT_SIGNED_IN}
                failure={signIn.notSignedIn.failure}
            />
        );
    return null;
};
