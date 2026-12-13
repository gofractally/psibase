// The address a terminal client's link names
// (`https://supervisor.<root>/cli-login.html#v=2&k=…&p=…&n=…&m=…`, see "Signing
// in to the terminal client through the browser" in
// doc/src/specifications/app-architecture/client-plugins.md).
//
// The account's signing key is kept by the vault, on the vault's origin,
// and this origin cannot have it (gofractally/psibase#2334). So the page
// that signs a terminal in is the vault's, and this one only sends the
// visitor there with the link's fragment exactly as it came. The fragment
// is read by nothing here and reaches no server: it goes from one address
// bar to the next. Nothing is shown, asked or stored on the way.
//
// Inside another page it does nothing: the vault's page refuses to be
// framed, and what is approved there must be seen under its own address.
if (window.top === window) {
    const root = window.location.host.slice(window.location.host.indexOf(".") + 1);
    window.location.replace(`${window.location.protocol}//vault.${root}/cli-login.html${window.location.hash}`);
}
