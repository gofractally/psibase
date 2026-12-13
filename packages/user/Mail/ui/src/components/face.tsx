// A face: the picture an account's Profile has (a path of the profiles app's site, asked for through this page's
// own host, `/proxy/profiles/...`), and where there is none or it does not load, the account's first letter on a
// colour of its own.
import { useState } from "react";

import { hueOf } from "@/lib/format";

export const Face = ({ account, avatar, size }: { account: string; avatar?: string; size: number }) => {
    const [broken, setBroken] = useState("");
    if (avatar && broken !== avatar) return <img className="face" src={avatar.startsWith("/") ? `/proxy/profiles${avatar}` : avatar} alt="" width={size} height={size} onError={() => setBroken(avatar)} />;
    return (
        <span className="face letter" aria-hidden style={{ width: size, height: size, fontSize: size * 0.45, background: `hsl(${hueOf(account)} 42% 44%)` }}>
            {(Array.from(account)[0] ?? "?").toUpperCase()}
        </span>
    );
};
