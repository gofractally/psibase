// THE GUIDE OF A PERSON'S IMAGE, AND THE CREDIT FOR THE ROBOTS' DRAWINGS: the words of both, ONCE, for every page.
//
// A page that draws a person's image (person-coin.ts, name-preview.ts) has a way from the image to this guide: the
// guide's title is the image's tip, and choosing it opens the examples and, last and small, the credit.
//
// THE CREDIT IS OWED WHEREVER A ROBOT IS DRAWN. The robots' parts (robot-parts.ts) are based on drawings used under
// the Creative Commons Attribution licence, which asks of whoever shows them: name who made them, name the licence
// and link to it, and say that changes were made. That sentence is here, beside the parts it is for, and nowhere
// else: a page takes it from here and writes none of its own. It is in parts (`before`, the licence's link,
// `after`) so that a page can make the licence's name a link; `robotCredit()` is the same sentence whole, for where
// there can be no link.
//
// THE GUIDE is a title, which is the question it answers, and a few examples: what each shows (whose image, with a
// picture of their own or their robot, with a rim or none, and what the person is called under it) and its one
// line. WORDS AND WHAT IS SHOWN, NO DRAWING: a page draws the examples with its own elements, each image by
// `personCoin` (the picture is `GUIDE_PICTURE`, which is in this file: nothing is fetched for the guide).
//
// A PAGE SAYS ONLY WHAT IS SO ON ITS NETWORK. An example that speaks of something a network may not have says what
// it needs (`needs`), and A PAGE TAKES THE GUIDE FROM `imageGuide(network)`, which leaves out every example whose
// need is not met there: a page on a network where no picture is sold never tells a person that one is paid for.
// `IMAGE_GUIDE` is the words, whole; what a page draws is `imageGuide`'s answer. The credit is owed on every network.

/** One image of an example: whose it is, whether it shows a picture of their own (else their robot), and whether it has its rim. */
export type GuideImage = {
    account: string;
    picture: boolean;
    rim: boolean;
    /** What the person is called under the image, where the example is about that. */
    called?: string;
};

/**
 * What an example speaks of that a network may not have. `paid`: a picture of one's own inside the rim, or an image
 * with no rim, that an account pays for.
 */
export type GuideNeed = "paid";

/**
 * One example: its images in order, whether the first BECOMES the second (an arrow between them), and its one line.
 * `needs`: what a network must have for the example to be so there; none: it is so on every network.
 */
export type GuideExample = { id: string; images: readonly GuideImage[]; becomes: boolean; line: string; needs?: GuideNeed };

/** What a network has of what the guide speaks of. `paid`: a picture of one's own, and an image with no rim, can be paid for there. */
export type GuideNetwork = { paid: boolean };

/** The picture the examples use for "a picture of your own": hills under a sun. */
export const GUIDE_PICTURE: string = `data:image/svg+xml,${encodeURIComponent(
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><rect width="96" height="96" fill="#ffd9a0"/><circle cx="66" cy="34" r="14" fill="#ff8a3d"/><path d="M0 96V62l26-20 22 18 20-12 28 22v26z" fill="#3f7d5a"/><path d="M0 96V76l30-14 32 16 34-10v28z" fill="#2c5a40"/></svg>',
)}`;

export const IMAGE_GUIDE: { title: string; examples: readonly GuideExample[] } = {
    title: "Why does every account have its own image?",
    examples: [
        {
            // Two accounts that show the same picture and the same name: what tells them apart is the rim.
            id: "copy",
            images: [
                { account: "samlee", picture: true, rim: true, called: "Sam Lee" },
                { account: "sam-lee2", picture: true, rim: true, called: "Sam Lee" },
            ],
            becomes: false,
            line: "Anyone can copy your picture and the name you show. A copy has a rim of its own.",
        },
        {
            // One account: its robot, then a picture of its own in the same rim.
            id: "picture",
            images: [
                { account: "samlee", picture: false, rim: true },
                { account: "samlee", picture: true, rim: true },
            ],
            becomes: true,
            line: "A robot is free. A picture of your own is paid for, and so is every copy of it.",
            needs: "paid",
        },
        {
            id: "no-rim",
            images: [{ account: "samlee", picture: true, rim: false }],
            becomes: false,
            line: "An image with no rim costs the most to have, and to copy.",
            needs: "paid",
        },
    ],
};

/**
 * THE GUIDE FOR A NETWORK: its title, and the examples that are so there, in their order. An example that needs
 * what the network does not have is left out; only a plain `true` is a yes. What a page draws.
 */
export const imageGuide = (network: GuideNetwork): { title: string; examples: readonly GuideExample[] } => ({
    title: IMAGE_GUIDE.title,
    examples: IMAGE_GUIDE.examples.filter((one) => one.needs === undefined || (one.needs === "paid" && network?.paid === true)),
});

/** The credit for the robots' drawings: the words before the licence's name, the licence's name and its own page, the words after. */
export const ROBOT_CREDIT: { before: string; licence: { words: string; href: string }; after: string } = {
    before: "The robots are based on the Classic robots by Zikri Kader from Robohash (robohash.org), used under the ",
    licence: { words: "Creative Commons Attribution licence (CC BY 4.0)", href: "https://creativecommons.org/licenses/by/4.0/" },
    after: ", redrawn as vector art with changes and new parts of our own.",
};

/** The credit as one sentence, for where there can be no link. */
export const robotCredit = (): string => `${ROBOT_CREDIT.before}${ROBOT_CREDIT.licence.words}${ROBOT_CREDIT.after}`;
