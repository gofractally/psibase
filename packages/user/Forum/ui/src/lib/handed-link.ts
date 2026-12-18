// THE ADDRESSES FORUM HANDS TO PEOPLE (an invite link; a post's permalink): always Forum's address in Home
// (`https://home.<network>/@forum/…`), built by the one helper of the library. Never this frame's own origin: an
// address of Forum's own host, opened where that host has no session, is sent round by the node and arrives without
// what follows `#`, which for an invite link is the secret.
import { appAddressInDock } from "@psibase/common-lib";

type At = { protocol: string; host: string };

/** The invite link of the community at `base` (`/c/<slug>`): its join page in Home, the secret after `#`. */
export const joinLink = (base: string, secret: string, at: At = window.location): string => appAddressInDock(`${base}/join`, secret, at);

/**
 * A POST'S PERMALINK: post `number` of topic `topic` in the community at `base` (`/c/<slug>`), as its address in
 * Home. What the "#3" on a post links to, so that the address a person copies from it opens in Home wherever it is
 * pasted.
 */
export const postLink = (base: string, topic: number, number: number, at: At = window.location): string => `${postsLink(base, topic, at)}${number}`;

/**
 * THE ADDRESS OF A TOPIC'S POSTS in Home, to which a post's number is added (`postLink`): what the plugin is told so
 * that it knows a link to a post of this topic when a post's text holds one (a quote's first line: ./quote.ts).
 */
export const postsLink = (base: string, topic: number, at: At = window.location): string => appAddressInDock(`${base}/t/${topic}/`, "", at);

/** The same post's path inside Forum (what the page's own router goes to). */
export const postPath = (base: string, topic: number, number: number): string => `${base}/t/${topic}/${number}`;
