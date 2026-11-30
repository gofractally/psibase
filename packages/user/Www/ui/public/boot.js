// Runs before the first paint (a classic script in <head>): shows the view
// this browser last had, so someone who is signed in does not see the
// landing page flash by on every visit. What is kept is one word, "home" or
// "landing"; it says nothing of who was here. main.ts then asks the node
// and corrects it. The chosen theme is applied here for the same reason.
(function () {
    var root = document.documentElement;
    root.classList.add("js");
    try {
        // The theme chosen in the account menu (home.ts), under the key the
        // other apps' theme switch uses on their own origins.
        var theme = localStorage.getItem("vite-ui-theme");
        if (theme === "light" || theme === "dark") root.dataset.theme = theme;
        if (localStorage.getItem("www.view") === "home") root.dataset.view = "home";
    } catch (e) {
        // No storage: the landing page, until the node says otherwise.
    }
})();
