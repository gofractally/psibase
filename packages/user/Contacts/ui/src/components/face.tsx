// A person's face: the picture their Profile has (a path of the profiles
// app's site, as the Contacts plugin had it from Profiles' plugin; asked
// for through this page's own host, `/proxy/profiles/...`, because a page
// may not ask another app's host), and
// where there is none, or it does not load, the identicon every app draws
// for the account's name (../identicon.ts).
import { useState } from "react";

import type { Contact } from "@/lib/plugin";

import { identicon } from "@/identicon";
import { pictureUrl } from "@/lib/words";

export const Identicon = ({ account, size }: { account: string; size: number }) => {
    const { hue, cells } = identicon(account);
    return (
        <svg viewBox="0 0 7 7" width={size} height={size} aria-hidden data-testid="identicon" className="shrink-0">
            <rect width="7" height="7" rx="1.5" fill="#27272a" />
            {cells.map(([x, y]) => (
                <rect key={`${x}.${y}`} x={x} y={y} width="1.02" height="1.02" fill={`hsl(${hue} 65% 62%)`} />
            ))}
        </svg>
    );
};

export const Face = ({
    contact,
    size,
}: {
    contact: Pick<Contact, "account" | "avatar">;
    size: number;
}) => {
    /** The picture that did not load: the identicon stands in for that one, and a later picture is tried again. */
    const [broken, setBroken] = useState("");
    if (!contact.avatar || broken === contact.avatar) return <Identicon account={contact.account} size={size} />;
    return (
        <img
            src={pictureUrl(contact.avatar)}
            alt=""
            width={size}
            height={size}
            data-testid="picture"
            onError={() => setBroken(contact.avatar)}
            style={{ width: size, height: size }}
            className="shrink-0 rounded-[21%] border object-cover"
        />
    );
};
