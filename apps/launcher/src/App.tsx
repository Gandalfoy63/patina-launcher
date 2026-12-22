import { cx, Skeleton } from "@patina/ui";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { createHashRouter, RouterProvider } from "react-router";
import { QueryError } from "./components/ErrorMessage";
import { RouteError } from "./components/RouteError";
import { I18nProvider } from "./i18n/I18nProvider";
import { LaunchOverlay } from "./launch/LaunchOverlay";
import { useBigPicture } from "./lib/bigPicture";
import { useBootstrap } from "./lib/queries";
import { useReduceMotionSetting } from "./lib/useAppearance";
import { isOverlayWindow } from "./lib/window";
import { Overlay } from "./overlay/Overlay";
import { BigPictureHome } from "./screens/BigPictureHome";
import { GamePage } from "./screens/GamePage";
import { Home } from "./screens/Home";
import { Library } from "./screens/Library";
import { Onboarding } from "./screens/Onboarding";
import { LibraryLayout } from "./shell/LibraryLayout";
import { Shell } from "./shell/Shell";

/**
 * Screens other than Home, the library and a game's page load on their own,
 * so the window opens without reading them all. The page before stays until
 * the next is there.
 */
const screens = {
  chat: () => import("./screens/Chat").then(({ Chat }) => ({ Component: Chat })),
  discover: () => import("./screens/Discover").then(({ Discover }) => ({ Component: Discover })),
  downloads: () =>
    import("./screens/Downloads").then(({ Downloads }) => ({ Component: Downloads })),
  friends: () => import("./screens/Friends").then(({ Friends }) => ({ Component: Friends })),
  groups: () => import("./screens/Groups").then(({ Groups }) => ({ Component: Groups })),
  person: () =>
    import("./screens/PersonPage").then(({ PersonPage }) => ({ Component: PersonPage })),
  requests: () => import("./screens/Requests").then(({ Requests }) => ({ Component: Requests })),
  series: () =>
    import("./screens/SeriesPage").then(({ SeriesPage }) => ({ Component: SeriesPage })),
  settings: () => import("./screens/Settings").then(({ Settings }) => ({ Component: Settings })),
  stats: () => import("./screens/Stats").then(({ Stats }) => ({ Component: Stats })),
  storeGame: () =>
    import("./screens/StoreGame").then(({ StoreGame }) => ({ Component: StoreGame })),
  recap: () =>
    import("./screens/YearInReview").then(({ YearInReview }) => ({ Component: YearInReview })),
};

/** Once the window has settled, reads the other screens one by one, so opening them is instant. */
const PRELOAD_DELAY_MS = 4_000;
const PRELOAD_GAP_MS = 250;

async function preloadScreens() {
  for (const load of Object.values(screens)) {
    // A screen that cannot load now is asked for again when it is opened.
    await load().catch(() => undefined);
    await new Promise((resolve) => setTimeout(resolve, PRELOAD_GAP_MS));
  }
}

const queryClient = new QueryClient({
  defaultOptions: {
    // Data is local, so refetching on focus only adds work; events keep it fresh.
    queries: { refetchOnWindowFocus: false, retry: 1, staleTime: 30_000 },
  },
});

/** Home is the hero layout in Big Picture, the rows layout on the desktop. */
function HomeRoute() {
  const bigPicture = useBigPicture();
  return bigPicture.data?.is_on ? <BigPictureHome /> : <Home />;
}

const router = createHashRouter([
  {
    element: <Shell />,
    errorElement: <RouteError />,
    HydrateFallback: () => null,
    children: [
      { index: true, element: <HomeRoute /> },
      { path: "discover", lazy: screens.discover },
      { path: "store/:catalogId", lazy: screens.storeGame },
      { path: "stats", lazy: screens.stats },
      { path: "recap/:year?", lazy: screens.recap },
      {
        element: <LibraryLayout />,
        children: [
          { path: "library", element: <Library /> },
          { path: "game/:gameId", element: <GamePage /> },
          { path: "series/:name", lazy: screens.series },
        ],
      },
      { path: "downloads", lazy: screens.downloads },
      { path: "requests", lazy: screens.requests },
      { path: "friends", lazy: screens.friends },
      { path: "people/:userId", lazy: screens.person },
      { path: "chat", lazy: screens.chat },
      { path: "chat/:userId", lazy: screens.chat },
      { path: "groups", lazy: screens.groups },
      { path: "groups/:groupId", lazy: screens.groups },
      { path: "settings", lazy: screens.settings },
    ],
  },
]);

function Root() {
  const bootstrap = useBootstrap();
  useReduceMotionSetting(bootstrap.data?.settings);
  const wasOnboarding = useRef(false);
  const isAppShown = !isOverlayWindow && bootstrap.data?.settings.is_onboarded === true;
  useEffect(() => {
    if (!isAppShown) return;
    const timer = setTimeout(() => void preloadScreens(), PRELOAD_DELAY_MS);
    return () => clearTimeout(timer);
  }, [isAppShown]);
  if (bootstrap.isPending) {
    return (
      <div className="launch-late flex h-full" aria-busy="true">
        <Skeleton className="h-full w-56 rounded-none" />
      </div>
    );
  }
  if (bootstrap.isError) {
    return (
      <I18nProvider language="system">
        <div className="p-8">
          <QueryError error={bootstrap.error} onRetry={() => void bootstrap.refetch()} />
        </div>
      </I18nProvider>
    );
  }
  if (!bootstrap.data.settings.is_onboarded) wasOnboarding.current = true;
  if (isOverlayWindow) {
    return (
      <I18nProvider language={bootstrap.data.settings.language}>
        <Overlay settings={bootstrap.data.settings} />
      </I18nProvider>
    );
  }
  return (
    <I18nProvider language={bootstrap.data.settings.language}>
      {bootstrap.data.settings.is_onboarded ? (
        <div className={cx("h-full", wasOnboarding.current && "launch-app-enter")}>
          <RouterProvider router={router} />
          <LaunchOverlay trigger="app-start" />
        </div>
      ) : (
        <Onboarding />
      )}
    </I18nProvider>
  );
}

export function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <Root />
    </QueryClientProvider>
  );
}
