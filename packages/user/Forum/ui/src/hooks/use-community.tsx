// The community a screen is about, as the shell read it (components/community-shell.tsx).
import { createContext, useContext } from "react";

import { type Category, type Community, type CommunityView, type Membership, ROLE, STANDING } from "@/plugin";

export type Here = {
    view: CommunityView;
    community: Community;
    categories: Category[];
    category: (id: number) => Category | undefined;
    membership: Membership | null;
    /** Its address in this page: `/c/<slug>`. */
    base: string;
    isMember: boolean;
    isStaff: boolean;
    isAdmin: boolean;
    isOwner: boolean;
    invited: boolean;
    banned: boolean;
    /** Silenced now: until when (seconds); 0: not. */
    silencedUntil: number;
    /** A member in good standing: may post, reply, like and flag. */
    canPost: boolean;
};

export const hereOf = (view: CommunityView, now = Date.now() / 1000): Here => {
    const m = view.membership;
    const isMember = !!m && (m.standing === STANDING.ok || m.standing === STANDING.silenced);
    const silencedUntil = m && m.standing === STANDING.silenced && m.until > now ? m.until : 0;
    return {
        view,
        community: view.community,
        categories: view.categories,
        category: (id) => view.categories.find((c) => c.id === id),
        membership: m,
        base: `/c/${view.community.slug}`,
        isMember,
        isStaff: isMember && m.role >= ROLE.moderator && m.role <= ROLE.admin,
        isAdmin: isMember && m.role === ROLE.admin,
        isOwner: isMember && m.owner,
        invited: !!m && m.standing === STANDING.invited && m.until > now,
        banned: !!m && m.standing === STANDING.banned,
        silencedUntil,
        canPost: isMember && !silencedUntil,
    };
};

export const HereContext = createContext<Here | null>(null);

/** The community of the screen; null on a screen that is not a community's. */
export const useHereMaybe = () => useContext(HereContext);

export const useHere = (): Here => {
    const here = useContext(HereContext);
    if (!here) throw new Error("not inside a community");
    return here;
};
