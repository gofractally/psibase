// A face: the picture an account's Profile has (a path of the profiles
// app's site, as the plugin had it from Profiles; asked for through this
// page's own host, `/proxy/profiles/...`, because a page may not ask
// another app's host), and where there is none, or it does not load, the
// identicon every app draws for the account's name. A group has the first
// letter of its name on a colour of its own.
import { useState } from "react";

import { hueOf, identicon } from "@/lib/identicon";

export const pictureUrl = (avatar: string): string => (avatar.startsWith("/") ? `/proxy/profiles${avatar}` : avatar);

export const Identicon = ({ account, size }: { account: string; size: number }) => {
    const { hue, cells } = identicon(account);
    return (
        <svg viewBox="0 0 7 7" width={size} height={size} aria-hidden data-testid="identicon" className="face">
            <rect width="7" height="7" rx="1.5" fill="#27272a" />
            {cells.map(([x, y]) => (
                <rect key={`${x}.${y}`} x={x} y={y} width="1.02" height="1.02" fill={`hsl(${hue} 65% 62%)`} />
            ))}
        </svg>
    );
};

export const Face = ({ account, avatar, size, online }: { account: string; avatar?: string; size: number; online?: boolean }) => {
    /** The picture that did not load: the identicon stands in for that one, and a later picture is tried again. */
    const [broken, setBroken] = useState("");
    return (
        <span className="face-box" style={{ width: size, height: size }}>
            {!avatar || broken === avatar ? (
                <Identicon account={account} size={size} />
            ) : (
                <img src={pictureUrl(avatar)} alt="" width={size} height={size} data-testid="picture" onError={() => setBroken(avatar)} className="face" />
            )}
            {online && <i className="online-dot" data-testid="online" role="img" aria-label="online" />}
        </span>
    );
};

export const GroupFace = ({ id, title, size }: { id: string; title: string; size: number }) => (
    <span className="face-box" style={{ width: size, height: size }}>
        <span className="face group-face" aria-hidden style={{ width: size, height: size, background: `hsl(${hueOf(id)} 45% 42%)`, fontSize: size * 0.45 }}>
            {Array.from(title.trim())[0]?.toUpperCase() ?? "#"}
        </span>
    </span>
);
