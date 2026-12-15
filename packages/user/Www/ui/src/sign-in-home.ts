// WHERE THE LANDING PAGE'S "Sign in" GOES: the network's sign-in page, FOR HOME (the app `home`, path "/"), so that
// the person who signs in or signs up from here is in Home as their account when the passkey has answered, with
// nothing more to press. Not a round for this app: this page is the network's static front page, and only Home's
// frame knows the user.
//
// The account module (common-lib account.ts) makes the sign-in page's address for THE APP ITS PAGE BELONGS TO and
// has no way to name another; this is that address for Home, spelt as the module spells its own (`signInPage`):
// `app`, `path`, and `asked=1`, which says a person pressed for it. It is a plain link: nothing is asked of a
// vault or a supervisor from this page.
export const HOME_APP = "home";

/** `at`: this page's `location` (`https://www.<root>/`). */
export const signInForHome = (at: Pick<Location, "protocol" | "host">): string => {
    const root = at.host.slice(at.host.indexOf(".") + 1);
    return `${at.protocol}//supervisor.${root}/sign-in.html?${new URLSearchParams({ app: HOME_APP, path: "/", asked: "1" })}`;
};
