import { createBrowserRouter } from "react-router-dom";

import { CommunityShell } from "@/components/community-shell";
import { Layout } from "@/components/layout";
import { AboutPage } from "@/pages/about";
import { CommunityPage } from "@/pages/community";
import { Directory } from "@/pages/directory";
import { JoinPage } from "@/pages/join";
import { MembersPage } from "@/pages/members";
import { NewCommunity } from "@/pages/new-community";
import { ReviewPage } from "@/pages/review";
import { SettingsPage } from "@/pages/settings";
import { TopicPage } from "@/pages/topic";

export const router = createBrowserRouter([
    {
        path: "/",
        element: <Layout />,
        children: [
            { path: "", element: <Directory /> },
            { path: "new", element: <NewCommunity /> },
            {
                path: "c/:slug",
                element: <CommunityShell />,
                children: [
                    { path: "", element: <CommunityPage /> },
                    { path: "t/:topic/:post?", element: <TopicPage /> },
                    { path: "members", element: <MembersPage /> },
                    { path: "about", element: <AboutPage /> },
                    { path: "review", element: <ReviewPage /> },
                    { path: "settings", element: <SettingsPage /> },
                    { path: "join", element: <JoinPage /> },
                    { path: "*", element: <CommunityPage /> },
                ],
            },
            { path: "*", element: <Directory /> },
        ],
    },
]);
