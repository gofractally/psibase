// THE CARD OF AN INVITE'S LINK: how the link looks where it is pasted (a
// chat, a post). Nothing of it is written here: the title, the description
// and the picture are what the link's own document says in its head, asked
// of the invite service through the plugin (`link_card`; query-service
// page.rs `Shown::link_card`, the one place the words are made). This file
// only places them: the picture's address under THE LINK'S OWN HOST, and
// that host's name for the small line. main.ts draws it.

/** What the invite service says of the link (client-plugin/api `LinkCard`). */
export type Served = { title: string; description: string; picture: string; width: number; height: number };

export type Card = {
    title: string;
    description: string;
    /** The picture's whole address, at the link's own host; "": no picture is shown. */
    picture: string;
    /** The link's host, as the small line names it. */
    host: string;
    /** The picture's shape, as CSS `aspect-ratio` takes it. */
    shape: string;
};

/**
 * The card of `link` (the whole link, as it is shared), from what the invite service said.
 * The picture is taken only from the link's own host: an address that leads anywhere else is no picture.
 */
export const cardOf = (served: Served, link: string): Card => {
    const at = new URL(link);
    let picture = "";
    if (served.picture) {
        try {
            // (The service gives a path of its own host. Whatever it gave, only an address AT THAT HOST is asked for.)
            const made = new URL(served.picture, at.origin);
            if (made.origin === at.origin) picture = made.href;
        } catch {
            // No address: no picture.
        }
    }
    const whole = (n: number) => Number.isInteger(n) && n > 0;
    return {
        title: served.title,
        description: served.description,
        picture,
        host: at.host,
        // (What a large link picture measures where the service did not say: 1200 by 630.)
        shape: whole(served.width) && whole(served.height) ? `${served.width} / ${served.height}` : "1200 / 630",
    };
};
