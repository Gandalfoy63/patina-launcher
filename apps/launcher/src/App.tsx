import { cx, Skeleton } from "@patina/ui";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useRef } from "react";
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
import { Chat } from "./screens/Chat";
import { Discover } from "./screens/Discover";
import { Downloads } from "./screens/Downloads";
import { Friends } from "./screens/Friends";
import { GamePage } from "./screens/GamePage";
import { Groups } from "./screens/Groups";
import { Home } from "./screens/Home";
import { Library } from "./screens/Library";
import { Onboarding } from "./screens/Onboarding";
import { PersonPage } from "./screens/PersonPage";
import { Requests } from "./screens/Requests";
import { SeriesPage } from "./screens/SeriesPage";
import { Settings } from "./screens/Settings";
import { Stats } from "./screens/Stats";
import { StoreGame } from "./screens/StoreGame";
import { YearInReview } from "./screens/YearInReview";
import { LibraryLayout } from "./shell/LibraryLayout";
import { Shell } from "./shell/Shell";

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
    children: [
      { index: true, element: <HomeRoute /> },
      { path: "discover", element: <Discover /> },
      { path: "store/:catalogId", element: <StoreGame /> },
      { path: "stats", element: <Stats /> },
      { path: "recap/:year?", element: <YearInReview /> },
      {
        element: <LibraryLayout />,
        children: [
          { path: "library", element: <Library /> },
          { path: "game/:gameId", element: <GamePage /> },
          { path: "series/:name", element: <SeriesPage /> },
        ],
      },
      { path: "downloads", element: <Downloads /> },
      { path: "requests", element: <Requests /> },
      { path: "friends", element: <Friends /> },
      { path: "people/:userId", element: <PersonPage /> },
      { path: "chat", element: <Chat /> },
      { path: "chat/:userId", element: <Chat /> },
      { path: "groups", element: <Groups /> },
      { path: "groups/:groupId", element: <Groups /> },
      { path: "settings", element: <Settings /> },
    ],
  },
]);

function Root() {
  const bootstrap = useBootstrap();
  useReduceMotionSetting(bootstrap.data?.settings);
  const wasOnboarding = useRef(false);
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
