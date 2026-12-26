import { Button } from "@shared/shadcn/ui/button";

import type { SignIn } from "../hooks/use-sign-in";
import { NOT_ACCEPTED, NOT_SIGNED_IN } from "../lib/failure";
import { FailureNote } from "./failure-note";

/**
 * What the prompt's sign-in has to say (hooks/use-sign-in.ts), for each of its three roads. Nothing while there is
 * nothing to say.
 *
 * - The sign-in did not happen: the sentence and the reason. What was pressed is there to press again.
 * - The person is signed in and the invite was not accepted: the sentence, the reason, and the two presses. (Never
 *   a form's own button: the note may stand inside a form.)
 */
export const SignInNote = ({ signIn }: { signIn: SignIn }) => {
    if (signIn.notSignedIn)
        return (
            <FailureNote
                sentence={NOT_SIGNED_IN}
                failure={signIn.notSignedIn.failure}
            />
        );
    if (signIn.notAccepted)
        return (
            <FailureNote
                sentence={NOT_ACCEPTED}
                failure={signIn.notAccepted.failure}
            >
                <div className="mt-3 flex gap-2">
                    <Button
                        type="button"
                        size="sm"
                        disabled={signIn.accepting}
                        onClick={() => void signIn.acceptAgain()}
                    >
                        Try again
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        disabled={signIn.accepting}
                        onClick={signIn.goOn}
                    >
                        Continue
                    </Button>
                </div>
            </FailureNote>
        );
    return null;
};
