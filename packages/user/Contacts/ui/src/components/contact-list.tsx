import type { Contact } from "@/lib/plugin";

import { nameShown } from "@/lib/words";

import { Face } from "./face";

/**
 * The rows, in the order the plugin gives them. EACH PERSON IS SHOWN
 * THROUGH THEIR PROFILE (as the Contacts plugin has it from Profiles'
 * plugin): the picture, or the identicon of the account where there is
 * none; first line the user's own nickname for them, else the name their
 * profile gives, else the account; second the account, and the profile's
 * name where the nickname stands above it; then the few words the profile
 * says, and the user's own note. Pressing a row opens "Change a contact".
 */
export const ContactList = ({
    contacts,
    onOpen,
}: {
    contacts: Contact[];
    onOpen: (account: string) => void;
}) => (
    <ul className="divide-y" data-testid="contacts">
        {contacts.map((contact) => {
            const name = nameShown(contact);
            return (
                <li key={contact.account}>
                    <button
                        type="button"
                        onClick={() => onOpen(contact.account)}
                        data-testid="contact-row"
                        data-account={contact.account}
                        className="hover:bg-muted/50 flex min-h-11 w-full items-start gap-3 px-2 py-3 text-left"
                    >
                        <Face contact={contact} size={44} />
                        <span className="min-w-0 flex-1">
                            <span className="block truncate font-medium" data-testid="name">{name}</span>
                            <span className="text-muted-foreground block truncate text-sm" data-testid="who">
                                @{contact.account}
                                {contact.nickname && contact.display_name ? ` · ${contact.display_name}` : ""}
                            </span>
                            {contact.bio && (
                                <span className="text-muted-foreground mt-0.5 line-clamp-2 block text-sm break-words" data-testid="bio">
                                    {contact.bio}
                                </span>
                            )}
                            {contact.note && (
                                <span className="mt-0.5 block text-sm break-words" data-testid="note">
                                    <span className="text-muted-foreground">Your note: </span>
                                    {contact.note}
                                </span>
                            )}
                        </span>
                    </button>
                </li>
            );
        })}
    </ul>
);
