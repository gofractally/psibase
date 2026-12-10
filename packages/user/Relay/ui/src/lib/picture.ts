// A NETWORK'S PICTURE, as the relay app's plugin answers it (`logo`): the
// image and its kind. The plugin has fetched it and checked it against
// what the network's name proof names; the page checks nothing of its own
// and keeps nothing. No bytes, or a kind that is not one of the three:
// the neutral mark.
const KINDS = ["image/png", "image/jpeg", "image/webp"];

/** The picture as an address a page can draw (`data:`), or "". `image`: bytes as the plugin's answer is carried (hex). */
export const pictureOf = (logo: { image?: string; content_type?: string } | null | undefined): string => {
    const pairs = logo?.image?.match(/[0-9a-fA-F]{2}/g) ?? [];
    if (!pairs.length || !KINDS.includes(logo?.content_type ?? "")) return "";
    let text = "";
    for (const pair of pairs) text += String.fromCharCode(parseInt(pair, 16));
    return `data:${logo!.content_type};base64,${btoa(text)}`;
};
