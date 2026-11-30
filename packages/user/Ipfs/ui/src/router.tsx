import { createBrowserRouter } from "react-router-dom";

import { Files } from "@/pages/files";

import { Layout } from "@/components/layout";

import { ProtectedRoute } from "@shared/components/protected-route";

export const router = createBrowserRouter([
    {
        path: "/",
        element: <Layout />,
        children: [
            {
                path: "",
                element: (
                    <ProtectedRoute>
                        <Files />
                    </ProtectedRoute>
                ),
            },
        ],
    },
]);
