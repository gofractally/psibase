import { Button } from "@shared/shadcn/ui/button";

/** Nobody is signed in: this sentence, and the client's own sign-in. */
export const SignedOut = ({ onSignIn }: { onSignIn: () => void }) => (
    <div className="mx-auto mt-10 flex w-full max-w-md items-center gap-3 p-6 text-sm" data-testid="signed-out">
        <p>Sign in to see your contacts.</p>
        <Button onClick={onSignIn} data-testid="sign-in">Sign in</Button>
    </div>
);

/** The list is empty (the list's watch says `status.contacts` is 0). */
export const NoContacts = ({
    onAdd,
    onBringIn,
}: {
    onAdd: () => void;
    onBringIn: () => void;
}) => (
    <div className="mx-auto mt-10 w-full max-w-xl space-y-5 p-6 text-center text-sm" data-testid="no-contacts">
        <h2 className="text-lg font-semibold">You have no contacts yet.</h2>
        <p>
            A contact is an account you gave a name of your own, so that you can find it again and recognise it.
            Your contacts are kept on this device only. Nobody else can see them, and they are not stored on the
            network.
        </p>
        <p>
            <Button onClick={onAdd} data-testid="add">Add a contact</Button>
        </p>
        <p className="flex flex-wrap items-center justify-center gap-3">
            Used Contacts on another device?
            <Button variant="outline" onClick={onBringIn} data-testid="bring-in">Bring in a saved list</Button>
        </p>
        <p className="text-muted-foreground">
            Contacts you kept with the old Profiles page are not carried over. Add them again here.
        </p>
    </div>
);
