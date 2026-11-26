import { createRootRoute, createRoute, createRouter, Outlet } from "@tanstack/react-router";
import { AuthProvider } from "./auth-context";
import { LoginPage, SetupPage } from "./auth-pages";
import { AppRoute } from "./app-route";
import { NewThreadPage } from "./new-thread-page";
import { ThreadPage } from "./thread-page";

function RootLayout() {
  return (
    <AuthProvider>
      <Outlet />
    </AuthProvider>
  );
}

const rootRoute = createRootRoute({ component: RootLayout });

const setupRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/setup",
  validateSearch: (search: Record<string, unknown>) => ({
    token: typeof search.token === "string" ? search.token : "",
  }),
  component: SetupPage,
});

const loginRoute = createRoute({
  getParentRoute: () => rootRoute,
  path: "/login",
  component: LoginPage,
});

const appRoute = createRoute({
  getParentRoute: () => rootRoute,
  id: "app",
  component: AppRoute,
});

const newThreadRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/",
  component: NewThreadPage,
});

const threadRoute = createRoute({
  getParentRoute: () => appRoute,
  path: "/thread/$threadId",
  component: ThreadPage,
});

const routeTree = rootRoute.addChildren([
  setupRoute,
  loginRoute,
  appRoute.addChildren([newThreadRoute, threadRoute]),
]);

export const router = createRouter({ routeTree, defaultPreload: "intent" });

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
