import type { Contact } from "@/lib/plugin";

import { nameShown, profilesUrl } from "@/lib/words";

/**
 * The rows, in the order the plugin gives them. First line: the nickname,
 * or the account where there is none. Second: the account, then what the
 * account says its name is, if known. Third: the note. Pressing a row
 * opens "Change a contact".
 */
export const ContactList = ({
    contacts,
    location,
    onOpen,
}: {
    contacts: Contact[];
    location: { protocol: string; host: string };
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
                        className="hover:bg-muted/50 flex w-full items-start gap-3 px-2 py-3 text-left"
                    >
                        {contact.avatar ? (
                            <img
                                src={profilesUrl(location, contact.avatar)}
                                alt=""
                                data-testid="picture"
                                className="size-10 shrink-0 rounded-md border object-cover"
                            />
                        ) : (
                            <span
                                aria-hidden
                                data-testid="letter"
                                className="bg-muted flex size-10 shrink-0 items-center justify-center rounded-md border font-medium"
                            >
                                {Array.from(name)[0]}
                            </span>
                        )}
                        <span className="min-w-0 text-sm">
                            <span className="block truncate font-medium">{name}</span>
                            <span className="text-muted-foreground block truncate">
                                {contact.display_name
                                    ? `${contact.account} · ${contact.display_name}`
                                    : contact.account}
                            </span>
                            {contact.note && <span className="block break-words">{contact.note}</span>}
                        </span>
                    </button>
                </li>
            );
        })}
    </ul>
);
