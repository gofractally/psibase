// THE ADDRESS A PICTURE IS SHOWN FROM, made of where the plugin says the picture is.
//
// The plugin names the picture by a path of this app's own host that ends in the account's TEXT (`/avatar/<account>`).
// An account whose name does not fit an account number is written as the text of its number, `#` and thirteen
// characters (gofractally/psibase#2718), and in an address `#` begins the part a browser keeps to itself: asked for
// as it is written, the node is asked for `/avatar/` and the picture never shows. So each part of the path is
// written as an address writes it (`%23…`) where the address is made, and nowhere else: what the plugin says stays
// the account's text.
//
// WHAT A PICTURE'S PATH IS, AND HOW IT IS WRITTEN, IS THE RULE EVERY PAGE SHARES (shared-ui lib/picture-path.ts
// `writtenPicturePath`). TEXT THAT IS NO PATH OF A PICTURE HAS NO ADDRESS (undefined): the page shows no picture for
// it. Only the path is asked of that rule, and not whether the address stays as it was written: the address is a
// whole path from the root of this page's own host, and `..` cannot leave the host.
//
// The picture's address does not change when the picture does: the block it changed in makes it another address to
// the browser.
import { writtenPicturePath } from "../../../../shared-ui/lib/picture-path.ts";

export const pictureAddress = (picture: string, pictureBlock: number): string | undefined => writtenPicturePath(picture, pictureBlock);
