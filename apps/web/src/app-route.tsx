import { useEffect } from "react";
import { Outlet, useNavigate } from "@tanstack/react-router";
import { useAuth } from "./auth-context";
import { GatewayProvider } from "./gateway-context";
import { WorkspaceProvider } from "./workspace-context";
import { AppShell } from "./app-shell";
import { BrandMark } from "./brand-mark";
import { Button } from "@/components/ui/button";
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyTitle,
} from "@/components/ui/empty";
import { Spinner } from "@/components/ui/spinner";

export function AppRoute() {
  const { loading, setupStatus, me, error } = useAuth();
  const navigate = useNavigate();

  useEffect(() => {
    if (loading) return;
    if (!setupStatus?.configured) {
      void navigate({ to: "/setup", search: { token: "" }, replace: true });
      return;
    }
    if (!me) void navigate({ to: "/login", replace: true });
  }, [loading, me, navigate, setupStatus?.configured]);

  if (loading) {
    return (
      <div className="app-loading flex h-full flex-col items-center justify-center gap-3 text-sm text-muted-foreground">
        <BrandMark className="size-12 text-lg" />
        <span className="flex items-center gap-2">
          <Spinner /> 正在连接工作区…
        </span>
      </div>
    );
  }

  if (error && !setupStatus) {
    return (
      <div className="app-loading error-state flex h-full items-center justify-center p-6">
        <Empty>
          <EmptyHeader>
            <EmptyTitle>网关不可用</EmptyTitle>
            <EmptyDescription>{error}</EmptyDescription>
          </EmptyHeader>
          <EmptyContent>
            <Button variant="outline" onClick={() => window.location.reload()}>
              重试
            </Button>
          </EmptyContent>
        </Empty>
      </div>
    );
  }

  if (!setupStatus?.configured || !me) return null;

  return (
    <GatewayProvider>
      <WorkspaceProvider>
        <AppShell>
          <Outlet />
        </AppShell>
      </WorkspaceProvider>
    </GatewayProvider>
  );
}
