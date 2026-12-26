// WHICH PAGE THIS IS: the page of a shared account (auth-multi). The account is named in the address:
// #/<account>/people, #/<account>/waiting, #/<account>/waiting/<proposal>. With nothing in the address the page
// leads to `list`: the app's first page, where a person sees the accounts they control and makes one (../new).
export const config = { tabs: ["people", "waiting"], shared: true, list: "/new.html" };
