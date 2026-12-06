import { Billing } from "@/components/billing";
import { VirtualServer } from "@/components/virtual-server";

import { PageContainer } from "@shared/components/page-container";

export const Resources = () => {
    return (
        <PageContainer className="space-y-6">
            <div>
                <h2 className="text-lg font-medium">Resources</h2>
                <p className="text-muted-foreground text-sm">
                    Configure virtual server resources and billing settings.
                </p>
            </div>

            <div className="space-y-6">
                <VirtualServer />
                <Billing />
            </div>
        </PageContainer>
    );
};
