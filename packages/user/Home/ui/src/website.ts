// THE NETWORK'S WEBSITE, from the network's menu: the last row of the menu leads to the network's front page (the app
// `www`), which says what the network is to anyone. A plain link in this tab: Back returns to Home.

/** `network`: the network's name as the bar shows it. `at`: this page's `location` (`https://home.<root>/`). */
export const websiteRow = (network: string, at: { protocol: string; host: string }): { label: string; href: string } => ({
    label: `${network} website`,
    href: `${at.protocol}//www.${at.host.slice(at.host.indexOf(".") + 1)}/`,
});
