import { NavLink, Outlet } from "react-router-dom";

/**
 * The shell of every screen. THE PAGE DRAWS NO BAR OF ITS OWN: it is used
 * in Home, whose one bar names the app and the account
 * (Supervisor/DOCK-APPS.md, sections 3 and 10). The first line of the page
 * is its four places: the account's own Ethereum, the bridge, the relay,
 * and (the gear) Settings. About is reached from each "i" and from
 * Settings.
 */
export const Layout = () => (
    <div className="page">
        <nav className="places" aria-label="Ethereum" data-testid="places">
            <NavLink to="/" end data-testid="tab-wallet">
                Wallet
            </NavLink>
            <NavLink to="/bridge" data-testid="tab-bridge">
                Bridge
            </NavLink>
            <NavLink to="/relay" data-testid="tab-relay">
                Relay
            </NavLink>
            <NavLink to="/settings" className="gear" aria-label="Settings" title="Settings" data-testid="tab-settings">
                <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
                    <circle cx="12" cy="12" r="3" />
                    <circle cx="12" cy="12" r="7.5" />
                    <path d="M12 1.5v3M12 19.5v3M1.5 12h3M19.5 12h3M4.6 4.6l2.1 2.1M17.3 17.3l2.1 2.1M4.6 19.4l2.1-2.1M17.3 6.7l2.1-2.1" />
                </svg>
            </NavLink>
        </nav>
        <main>
            <Outlet />
        </main>
    </div>
);
