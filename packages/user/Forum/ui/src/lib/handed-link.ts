// THE ADDRESSES FORUM HANDS TO PEOPLE (an invite link; later a post's permalink): always Forum's address in Home
// (`https://home.<network>/@forum/…`), built by the one helper of the library. Never this frame's own origin: an
// address of Forum's own host, opened where that host has no session, is sent round by the node and arrives without
// what follows `#`, which for an invite link is the secret.
import { appAddressInDock } from "@psibase/common-lib";

type At = { protocol: string; host: string };

/** The invite link of the community at `base` (`/c/<slug>`): its join page in Home, the secret after `#`. */
export const joinLink = (base: string, secret: string, at: At = window.location): string => appAddressInDock(`${base}/join`, secret, at);
