import { useEffect } from "react";
import { Outlet, useNavigate } from "@tanstack/react-router";
import { useAuth } from "./auth-context";
import { GatewayProvider } from "./gateway-context";
import { WorkspaceProvider } from "./workspace-context";
import { AppShell } from "./app-shell";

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
      <div className="app-loading">
        <div className="brand-mark large"><span>›_</span></div>
        <span>Connecting to your workspace…</span>
      </div>
    );
  }

  if (error && !setupStatus) {
    return (
      <div className="app-loading error-state">
        <strong>Gateway unavailable</strong>
        <span>{error}</span>
        <button className="button secondary" onClick={() => window.location.reload()}>Retry</button>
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

