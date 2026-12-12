// WHO TO WRITE TO (`people(filter)`): the people the account talks to,
// narrowed by what is typed, and the account whose exact name is typed
// (Chat's own service says whether it has a chat key: Contacts is not
// needed for that). With the names and pictures Profiles has. An account
// that has published no chat key cannot be written to yet, and is shown so.
//
// A NICKNAME OF THE PERSON'S CONTACTS is Contacts' to say, and Contacts
// asks the person, once, whether Chat may look names up. THAT QUESTION IS
// RAISED ONLY BY A PRESS HERE ("Search my contacts"), never by opening the
// sheet or by a key: `people` asks Contacts nothing until Chat is allowed,
// and from then it finds nicknames as they are typed, with no press. Why a
// press and not a search that asks by itself after a pause: in the dock
// Contacts' question is a sheet over this page, and a sheet that comes up
// while somebody types an account name they know takes the page from under
// their keys for something they did not ask for. After "Not now" nothing
// is offered again in this session (Contacts keeps that answer until it
// starts again, and would only refuse); a question that was closed without
// an answer can be asked again, by a button that says so.
import { Check, Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { Account } from "@/components/account";
import { Face } from "@/components/face";
import { useChat } from "@/hooks/use-chat";
import { grantOf } from "@/identity";
import { type Person, why } from "@/plugin";

export const PeoplePicker = ({
    chosen,
    onPick,
    exclude = [],
    full = false,
    label,
}: {
    /** The accounts ticked (a picker of several); undefined: a press picks one and that is all. */
    chosen?: string[];
    onPick: (person: Person) => void;
    /** Accounts not offered (the members a group already has, oneself). */
    exclude?: string[];
    /** No more may be ticked. */
    full?: boolean;
    label: string;
}) => {
    const { plugin, user, lookup, setLookup, proceed } = useChat();
    const [filter, setFilter] = useState("");
    const [people, setPeople] = useState<Person[] | null>(null);
    const [error, setError] = useState("");
    const [searching, setSearching] = useState(false);
    const asked = useRef(0);
    // Whether a nickname is found as it is typed: asked once a session, of the plugin, which asks the person nothing.
    const known = lookup.kind !== "unknown";
    useEffect(() => {
        if (known) return;
        void plugin.call("contacts_lookup", {}).then(
            (allowed) => setLookup({ kind: allowed ? "allowed" : "ask" }),
            () => setLookup({ kind: "ask" }),
        );
    }, [plugin, known, setLookup]);
    /** THE PRESS: Contacts is asked what the text stands for, and asks the person first where they have not decided. */
    const searchContacts = () => {
        const mine = ++asked.current;
        setSearching(true);
        setError("");
        plugin
            .call("people_in_contacts", { filter: filter.trim() })
            .then(
                (list) => {
                    setLookup({ kind: "allowed" });
                    if (mine === asked.current) setPeople(list);
                },
                (failure) => {
                    const need = grantOf(failure);
                    if (need) setLookup({ kind: "put-off", ...need });
                    else if (why(failure).startsWith("declined")) setLookup({ kind: "declined" });
                    else setError(why(failure));
                },
            )
            .finally(() => setSearching(false));
    };
    useEffect(() => {
        const mine = ++asked.current;
        plugin.call("people", { filter: filter.trim() }).then(
            (list) => {
                if (mine !== asked.current) return;
                setPeople(list);
                setError("");
            },
            (failure) => mine === asked.current && setError(why(failure)),
        );
    }, [plugin, filter]);
    const hidden = new Set([user, ...exclude]);
    const rows = (people ?? []).filter((p) => !hidden.has(p.account));
    const typed = filter.trim();
    return (
        <div className="picker">
            <label className="search">
                <Search aria-hidden />
                <input
                    type="search"
                    data-testid="people-filter"
                    aria-label={label}
                    placeholder="A name, or an exact account name"
                    autoCapitalize="none"
                    autoCorrect="off"
                    spellCheck={false}
                    maxLength={64}
                    value={filter}
                    onChange={(e) => setFilter(e.target.value)}
                />
            </label>
            {error && (
                <p role="alert" className="error">
                    {error}
                </p>
            )}
            {typed && lookup.kind === "ask" && (
                <div className="contacts-ask">
                    <button type="button" className="btn" data-testid="contacts-search" disabled={searching} onClick={searchContacts}>
                        <Search aria-hidden /> Search my contacts for “{typed}”
                    </button>
                    <small className="muted">Contacts asks you first, once, whether Chat may look up names.</small>
                </div>
            )}
            {lookup.kind === "declined" && (
                <p className="muted small pad" data-testid="contacts-refused">
                    Names are not looked up in your contacts: you answered “Not now” in Contacts. Type the exact account name of the person.
                </p>
            )}
            {lookup.kind === "put-off" && (
                <div className="contacts-ask" data-testid="contacts-refused">
                    <small className="muted">Names are not looked up in your contacts yet. Contacts says: {lookup.sentence}. You can type the exact account name of the person instead.</small>
                    {lookup.hop ? (
                        <button type="button" className="btn" data-testid="contacts-proceed" onClick={() => proceed(lookup.hop)}>
                            Continue in Contacts
                        </button>
                    ) : (
                        typed && (
                            <button type="button" className="btn" data-testid="contacts-again" disabled={searching} onClick={searchContacts}>
                                <Search aria-hidden /> Ask me again, and search for “{typed}”
                            </button>
                        )
                    )}
                </div>
            )}
            <ul className="people" data-testid="people">
                {rows.map((person) => {
                    const ticked = chosen?.includes(person.account) ?? false;
                    const off = !person.has_chat_key || (full && !ticked);
                    const words = person.nickname || person.name;
                    return (
                        <li key={person.account}>
                            <button
                                type="button"
                                className="person"
                                data-testid="person"
                                data-person={person.account}
                                disabled={off}
                                aria-pressed={chosen ? ticked : undefined}
                                onClick={() => onPick(person)}
                            >
                                <Face account={person.account} avatar={person.avatar} size={40} />
                                <span className="person-names">
                                    {words && <span className="person-name">{words}</span>}
                                    <Account name={person.account} />
                                    {!person.has_chat_key && <small className="muted">has not opened Chat yet</small>}
                                </span>
                                {ticked && <Check aria-hidden className="tick" />}
                            </button>
                        </li>
                    );
                })}
            </ul>
            {people !== null && rows.length === 0 && (
                <p className="muted pad" data-testid="people-none">
                    {!typed
                        ? "Nobody yet. Type the exact account name of the person, or a nickname from your contacts."
                        : lookup.kind === "allowed"
                          ? `Nobody in your contacts matches "${typed}", and no account has exactly that name.`
                          : `No account has exactly the name "${typed}", and nobody you talk to matches it.`}
                </p>
            )}
        </div>
    );
};
