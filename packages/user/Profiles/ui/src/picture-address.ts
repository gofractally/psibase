// THE ADDRESS A PICTURE IS SHOWN FROM, made of where the plugin says the picture is.
//
// The plugin names the picture by a path of this app's own host that ends in the account's TEXT (`/avatar/<account>`).
// An account whose name does not fit an account number is written as the text of its number, `#` and thirteen
// characters (gofractally/psibase#2718), and in an address `#` begins the part a browser keeps to itself: asked for
// as it is written, the node is asked for `/avatar/` and the picture never shows. So each part of the path is
// written as an address writes it (`%23…`) HERE, where the address is made, and nowhere else: what the plugin says
// stays the account's text.
//
// The picture's address does not change when the picture does: the block it changed in makes it another address to
// the browser.
export const pictureAddress = (picture: string, pictureBlock: number): string => {
    const path = picture.split("/").map(encodeURIComponent).join("/");
    return pictureBlock ? `${path}?v=${pictureBlock}` : path;
};
