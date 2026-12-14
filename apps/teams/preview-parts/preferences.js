// ONLY IN THE LOCAL PREVIEW. On a network this address (/common/preferences.js)
// is the network's own script, which says the appearance the person chose in
// their settings. Here there is no network, so this stand-in keeps a choice
// for the preview and draws a small switch for it. No part of the app.
(function () {
    "use strict";
    var KEY = "teams-preview-appearance";
    var root = document.documentElement;
    var device = window.matchMedia("(prefers-color-scheme: dark)");
    var choice = function () {
        var asked = new URLSearchParams(location.search).get("appearance");
        var kept = null;
        try { kept = localStorage.getItem(KEY); } catch (e) { kept = null; }
        var value = asked || kept || "auto";
        return value === "dark" || value === "light" ? value : "auto";
    };
    var apply = function () {
        var value = choice();
        var scheme = value === "auto" ? (device.matches ? "dark" : "light") : value;
        root.setAttribute("data-scheme", scheme);
        root.style.colorScheme = scheme;
    };
    apply();
    device.addEventListener("change", apply);
    document.addEventListener("DOMContentLoaded", function () {
        if (new URLSearchParams(location.search).has("appearance")) return;
        var sheet = document.createElement("link");
        sheet.rel = "stylesheet";
        sheet.href = "/common/preview.css";
        document.head.appendChild(sheet);
        var box = document.createElement("div");
        box.id = "preview-appearance";
        box.setAttribute("role", "group");
        box.setAttribute("aria-label", "Preview appearance");
        ["auto", "light", "dark"].forEach(function (value) {
            var button = document.createElement("button");
            button.type = "button";
            button.textContent = value[0].toUpperCase() + value.slice(1);
            button.setAttribute("aria-pressed", String(choice() === value));
            button.addEventListener("click", function () {
                try { localStorage.setItem(KEY, value); } catch (e) { /* kept for this page only */ }
                apply();
                box.querySelectorAll("button").forEach(function (b) { b.setAttribute("aria-pressed", String(b === button)); });
            });
            box.appendChild(button);
        });
        document.body.appendChild(box);
    });
})();
