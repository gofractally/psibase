// WHO TO WRITE TO (`people(filter)`): the account itself first ("Notes to
// self"), the people it talks to, narrowed by what is typed, and THE
// ACCOUNT WHOSE EXACT NAME IS TYPED, whatever it is. Chat's own service
// says which of three things a name is (Contacts is not needed for that),
// and each is said in plain words:
//
//   1. no such account: the network has no account of that name;
//   2. an account that EXISTS and never opened Chat: there is no key to
//      seal a message to yet. It can be written to all the same: the
//      message waits on this device and is sent the first time they open
//      Chat. (Into a group it can be put only after that.)
//   3. ready: nothing is said.
//
// With the names and pictures Profiles has.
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
    // (A picker of several is a group's: the account itself is in it already, so it is not offered there.)
    const several = chosen !== undefined;
    const hidden = new Set(several ? [user, ...exclude] : exclude);
    const rows = (people ?? []).filter((p) => p.state !== "no-account" && !hidden.has(p.account));
    const gone = (people ?? []).find((p) => p.state === "no-account");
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
                    const unopened = person.state === "no-key";
                    // Nobody is put in a group before they have a chat key; a message to them can be written now.
                    const off = (several && unopened) || (full && !ticked);
                    const words = person.me ? "Notes to self" : person.nickname || person.name;
                    return (
                        <li key={person.account}>
                            <button
                                type="button"
                                className="person"
                                data-testid="person"
                                data-person={person.account}
                                data-state={person.me ? "me" : person.state}
                                disabled={off}
                                aria-pressed={several ? ticked : undefined}
                                onClick={() => onPick(person)}
                            >
                                <Face account={person.account} avatar={person.avatar} size={40} />
                                <span className="person-names">
                                    {words && <span className="person-name">{words}</span>}
                                    <Account name={person.account} />
                                    {person.me && <small className="muted">For you alone, kept on this device</small>}
                                    {unopened && <small className="muted">{several ? "has not opened Chat yet: can be added after they open Chat" : "has not opened Chat yet"}</small>}
                                </span>
                                {ticked && <Check aria-hidden className="tick" />}
                            </button>
                            {unopened && !several && (
                                <p className="muted small person-note" data-testid="person-waits">
                                    <Account name={person.account} /> has not opened Chat yet, so there is no key to seal a message to. You can write now: the message waits on this device and is sent the first time they open Chat.
                                </p>
                            )}
                        </li>
                    );
                })}
            </ul>
            {gone && (
                <p className="muted pad" data-testid="person-gone">
                    No such account: nobody on this network has the account name “{gone.account}”. Check the spelling; an account name is typed exactly.
                </p>
            )}
            {people !== null && rows.length === 0 && !gone && (
                <p className="muted pad" data-testid="people-none">
                    {!typed
                        ? "Nobody yet. Type the exact account name of the person, or a nickname from your contacts."
                        : lookup.kind === "allowed"
                          ? `Nobody in your contacts matches "${typed}", and "${typed}" cannot be an account name.`
                          : `"${typed}" cannot be an account name, and nobody you talk to matches it.`}
                </p>
            )}
        </div>
    );
};
