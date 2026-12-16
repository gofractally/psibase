import { useState } from "react";

import type { Contact } from "@/lib/plugin";

import { Face } from "./face";
import { dayOf } from "@/lib/words";
import { Button } from "@shared/shadcn/ui/button";
import { DialogFooter, DialogHeader, DialogTitle } from "@shared/shadcn/ui/dialog";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

import { CALLED_ID, WHO_WORDS, quietProps } from "@/lib/quiet";

/** What the plugin said when it did not do it; null: it is done. */
type Said = Promise<string | null>;

const Fields = ({
    nickname,
    note,
    onNickname,
    onNote,
}: {
    nickname: string;
    note: string;
    onNickname: (value: string) => void;
    onNote: (value: string) => void;
}) => (
    <>
        <div className="space-y-1.5">
            <Label htmlFor={CALLED_ID}>Nickname (only you see it)</Label>
            <Input id={CALLED_ID} value={nickname} autoComplete="off" onChange={(event) => onNickname(event.target.value)} />
        </div>
        <div className="space-y-1.5">
            <Label htmlFor="note">Note (only you see it)</Label>
            <Input id="note" value={note} autoComplete="off" onChange={(event) => onNote(event.target.value)} />
        </div>
    </>
);

/** The sentence under the fields: the plugin's, as it is. */
const Sentence = ({ text }: { text: string | null }) =>
    text ? <p role="alert" className="text-sm" data-testid="said">{text}</p> : null;

export const AddContact = ({
    onAdd,
    onCancel,
}: {
    onAdd: (account: string, nickname: string, note: string) => Said;
    onCancel: () => void;
}) => {
    const [account, setAccount] = useState("");
    const [nickname, setNickname] = useState("");
    const [note, setNote] = useState("");
    const [said, setSaid] = useState<string | null>(null);
    return (
        <form
            className="space-y-4"
            data-testid="add-form"
            onSubmit={(event) => {
                event.preventDefault();
                void onAdd(account, nickname, note).then(setSaid);
            }}
        >
            <DialogHeader>
                <DialogTitle>Add a contact</DialogTitle>
            </DialogHeader>
            <div className="space-y-1.5">
                <Label htmlFor={WHO_WORDS.id}>Account</Label>
                <Input value={account} onChange={(event) => setAccount(event.target.value)} {...quietProps(WHO_WORDS)} />
            </div>
            <Fields nickname={nickname} note={note} onNickname={setNickname} onNote={setNote} />
            <Sentence text={said} />
            <DialogFooter>
                <Button type="button" variant="outline" onClick={onCancel}>Cancel</Button>
                <Button type="submit">Add</Button>
            </DialogFooter>
        </form>
    );
};

export const ChangeContact = ({
    contact,
    onSave,
    onRemove,
    onCancel,
}: {
    /** As `contact(account)` gave it. */
    contact: Contact;
    onSave: (account: string, nickname: string, note: string) => Said;
    onRemove: (account: string) => Said;
    onCancel: () => void;
}) => {
    const [nickname, setNickname] = useState(contact.nickname);
    const [note, setNote] = useState(contact.note);
    const [said, setSaid] = useState<string | null>(null);
    const [removing, setRemoving] = useState(false);
    if (removing)
        return (
            <div className="space-y-4" data-testid="remove-confirm">
                <DialogHeader>
                    <DialogTitle>Remove {contact.account} from your contacts?</DialogTitle>
                </DialogHeader>
                <Sentence text={said} />
                <DialogFooter>
                    <Button type="button" variant="outline" onClick={() => { setRemoving(false); setSaid(null); }}>Keep</Button>
                    <Button type="button" variant="destructive" onClick={() => void onRemove(contact.account).then(setSaid)}>Remove</Button>
                </DialogFooter>
            </div>
        );
    return (
        <form
            className="space-y-4"
            data-testid="change-form"
            onSubmit={(event) => {
                event.preventDefault();
                void onSave(contact.account, nickname, note).then(setSaid);
            }}
        >
            <DialogHeader>
                <DialogTitle>Change a contact</DialogTitle>
            </DialogHeader>
            {/* The person, as their Profile shows them (through the Contacts plugin); the identicon where it has no picture. */}
            <div className="flex items-start gap-3" data-testid="profile-card">
                <Face contact={contact} size={56} />
                <div className="min-w-0 text-sm">
                    {contact.display_name && <p className="truncate text-base font-medium" data-testid="profile-name">{contact.display_name}</p>}
                    <p className={contact.display_name ? "text-muted-foreground" : "text-base font-medium"}>
                        @<span data-testid="account">{contact.account}</span>
                    </p>
                    {contact.bio && <p className="text-muted-foreground mt-1 break-words" data-testid="profile-bio">{contact.bio}</p>}
                </div>
            </div>
            <Fields nickname={nickname} note={note} onNickname={setNickname} onNote={setNote} />
            <Sentence text={said} />
            <p className="text-muted-foreground text-sm">Added on {dayOf(contact.added_at)}</p>
            <DialogFooter className="sm:justify-between">
                <Button type="button" variant="outline" onClick={() => { setRemoving(true); setSaid(null); }}>Remove</Button>
                <span className="flex gap-2">
                    <Button type="button" variant="outline" onClick={onCancel}>Cancel</Button>
                    <Button type="submit">Save</Button>
                </span>
            </DialogFooter>
        </form>
    );
};
