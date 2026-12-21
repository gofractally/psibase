import { NavLink, Outlet } from "react-router-dom";

/**
 * The shell of every screen. THE PAGE DRAWS NO BAR OF ITS OWN: it is used
 * in Home, whose one bar names the app and the account
 * (Supervisor/DOCK-APPS.md, sections 3 and 10). The first line of the page
 * is its three places.
 */
export const Layout = () => (
    <div className="page">
        <nav className="places" aria-label="Ethereum" data-testid="places">
            <NavLink to="/" end data-testid="tab-bridge">
                Bridge
            </NavLink>
            <NavLink to="/relay" data-testid="tab-relay">
                Relay
            </NavLink>
            <NavLink to="/about" data-testid="tab-about">
                About
            </NavLink>
        </nav>
        <main>
            <Outlet />
        </main>
    </div>
);
