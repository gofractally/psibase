import { Outlet } from "react-router-dom";

export const Layout = () => (
    <main className="mx-auto w-full max-w-3xl p-4">
        <Outlet />
    </main>
);
