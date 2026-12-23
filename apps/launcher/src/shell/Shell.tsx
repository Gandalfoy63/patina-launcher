import { CountBadge, cx, IconButton, Logo, SelectionMark } from "@patina/ui";
import { Gamepad2 } from "lucide-react";
import { useEffect, useRef } from "react";
import { NavLink, Outlet, useLocation, useNavigate } from "react-router";
import { useT } from "../i18n/I18nProvider";
import {
  useBigPicture,
  useBigPictureEvents,
  useBigPictureShortcut,
  useSetBigPicture,
} from "../lib/bigPicture";
import { useEntranceOnce } from "../lib/entrances";
import { installGamepadNavigation } from "../lib/gamepad";
import {
  useBackendEvents,
  useBootstrap,
  useChatStatus,
  useDepotStatus,
  useGroups,
  useThemes,
} from "../lib/queries";
import { useScrollMemory } from "../lib/scrollMemory";
import { installKeyboardNavigation } from "../lib/spatialNavigation";
import { useActivityReport } from "../lib/useActivityReport";
import { useAppearance } from "../lib/useAppearance";
import { useTenFoot } from "../lib/useTenFoot";
import { Backdrop } from "./Backdrop";
import { BigPictureShell } from "./BigPictureShell";
import { DepotLinkPrompt } from "./DepotLinkPrompt";
import { DiscordLoginResult } from "./DiscordLoginResult";
import { DownloadsBar } from "./DownloadsBar";
import { useSlidingItems } from "./motion";
import { NotificationCenter } from "./NotificationCenter";
import {
  ChatIcon,
  DiscoverIcon,
  DownloadsIcon,
  FriendsIcon,
  GroupsIcon,
  HomeIcon,
  LibraryIcon,
  RequestsIcon,
  SettingsIcon,
} from "./navIcons";
import { type NavItem, tabIndex } from "./navItems";
import { ProfileMenu } from "./ProfileMenu";
import { ScanButton } from "./ScanButton";
import { SearchBox } from "./SearchBox";
import { TrackingPaused } from "./TrackingPaused";
import { UpdatePrompt } from "./UpdatePrompt";

/** Above this, a sidebar count shows "9+". */
const MAX_NAV_COUNT = 9;

/**
 * The region that shows the pages on the desktop. A component of its own, so
 * what follows its scrolling starts over with it when Big Picture closes.
 */
function DesktopPage() {
  const { pathname } = useLocation();
  const ref = useRef<HTMLElement>(null);
  // The library is one page here: its own arrive inside its layout (LibraryLayout, GamePage).
  const isInLibrary = /^\/(library|game|series)\b/.test(pathname);
  useEntranceOnce(ref, isInLibrary ? "library-layout" : pathname);
  useScrollMemory(ref, "main");
  return (
    <main
      ref={ref}
      id="main"
      data-page="whole"
      className="min-h-0 flex-1 overflow-y-auto will-change-[transform,opacity]"
    >
      {/* A layer of its own too: the engine makes and drops the region's when a
          page scrolls and the next does not, and the page went blank with it. */}
      <div className="h-full will-change-transform">
        <Outlet />
      </div>
    </main>
  );
}

export function Shell() {
  const t = useT();
  const navigate = useNavigate();
  useBackendEvents();
  useBigPictureEvents();
  useBigPictureShortcut();
  useActivityReport();
  const depot = useDepotStatus();
  const location = useLocation();
  const settings = useBootstrap().data?.settings;
  const bigPicture = useBigPicture();
  const setBigPicture = useSetBigPicture();
  const isBigPicture = bigPicture.data?.is_on ?? false;
  useTenFoot(isBigPicture, settings);
  useAppearance(settings, useThemes().data);

  const unreadChat = useChatStatus(depot.data?.is_linked ?? false).data?.unread ?? 0;
  const unreadGroups = (useGroups(depot.data?.is_linked ?? false).data ?? []).reduce(
    (total, group) => total + group.unread + (group.my_role ? 0 : 1),
    0,
  );
  const items: NavItem[] = [
    { to: "/", label: t("nav-home"), icon: HomeIcon },
    { to: "/discover", label: t("nav-discover"), icon: DiscoverIcon },
    { to: "/library", label: t("nav-library"), icon: LibraryIcon },
    { to: "/downloads", label: t("nav-downloads"), icon: DownloadsIcon },
    // Requests go to the Depot owner, so they need a linked Depot.
    ...(depot.data?.is_linked
      ? [
          { to: "/requests", label: t("nav-requests"), icon: RequestsIcon },
          { to: "/friends", label: t("nav-friends"), icon: FriendsIcon },
          { to: "/chat", label: t("nav-chat"), icon: ChatIcon, count: unreadChat },
          { to: "/groups", label: t("nav-groups"), icon: GroupsIcon, count: unreadGroups },
        ]
      : []),
    { to: "/settings", label: t("nav-settings"), icon: SettingsIcon },
  ];

  const navRef = useRef<HTMLUListElement>(null);
  const navKey = [isBigPicture, ...items.map(({ to }) => to)].join(" ");
  useSlidingItems(navRef, navKey);

  // The shoulder buttons read the current tabs and path without reinstalling the poller.
  const switchTab = useRef<(delta: -1 | 1) => void>(() => undefined);
  switchTab.current = (delta) => {
    const current = Math.max(tabIndex(items, location.pathname), 0);
    const next = items[(current + delta + items.length) % items.length];
    if (next) navigate(next.to);
  };
  useEffect(() => installKeyboardNavigation(), []);
  useEffect(
    () =>
      installGamepadNavigation({
        onBack: () => navigate(-1),
        onTab: (delta) => switchTab.current(delta),
      }),
    [navigate],
  );

  // One backdrop for both, so its art stays when Big Picture opens or closes.
  if (isBigPicture) {
    return (
      <div className="relative isolate h-full">
        <Backdrop />
        <BigPictureShell items={items} />
      </div>
    );
  }

  // The regions keep a layer of their own for good: with one that came and went as
  // the backdrop faded, the web engine drew everything above it again, blank first.
  return (
    <div className="relative isolate h-full">
      <Backdrop />
      <div className="flex h-full">
        <DepotLinkPrompt />
        <DiscordLoginResult />
        <UpdatePrompt />
        <nav
          aria-label={t("nav-label")}
          className="relative z-20 flex w-16 shrink-0 flex-col border-border border-r bg-surface/85 will-change-transform lg:w-56"
        >
          <div className="flex h-14 items-center px-4">
            <Logo size={36} className="hidden lg:inline-flex" />
            <Logo variant="mark" size={32} className="lg:hidden" />
          </div>
          <ul
            ref={navRef}
            data-selection-track
            className="relative isolate flex flex-1 flex-col gap-1 px-2 py-2"
          >
            {items.map(({ to, label, icon: Icon, count }) => (
              <li key={to}>
                <NavLink
                  to={to}
                  end={to === "/"}
                  title={label}
                  className={({ isActive }) =>
                    cx(
                      "relative flex h-10 items-center rounded-md px-3 outline-none transition-colors duration-(--duration-fast) ease-standard focus-visible:ring-2 focus-visible:ring-focus",
                      isActive ? "text-fg" : "text-fg-muted hover:bg-surface-hover hover:text-fg",
                    )
                  }
                >
                  {({ isActive }) => (
                    <>
                      {isActive && <SelectionMark followsItem />}
                      {/* The mark slides under the labels: without a layer each, they would get one for that. */}
                      <span
                        data-slide={to}
                        className="flex min-w-0 flex-1 items-center gap-3 will-change-transform"
                      >
                        <Icon
                          aria-hidden
                          data-nav-icon
                          size={20}
                          weight={isActive ? "fill" : "regular"}
                          className={cx("shrink-0", isActive && "text-accent")}
                        />
                        <span className="hidden truncate lg:inline">{label}</span>
                        {count !== undefined && (
                          <CountBadge
                            count={count}
                            max={MAX_NAV_COUNT}
                            label={t("nav-unread", { count })}
                            className="ml-auto rounded-sm bg-accent px-1.5 text-on-accent text-xs tabular-nums"
                          />
                        )}
                      </span>
                    </>
                  )}
                </NavLink>
              </li>
            ))}
          </ul>
          <ProfileMenu />
        </nav>
        <div className="flex min-w-0 flex-1 flex-col">
          <header className="relative z-10 flex h-14 shrink-0 items-center justify-between gap-3 border-border border-b bg-surface/60 px-6 will-change-transform">
            <SearchBox />
            <div className="flex items-center gap-2">
              <TrackingPaused />
              <IconButton
                icon={Gamepad2}
                label={t("big-picture-open")}
                isLoading={setBigPicture.isPending}
                onClick={() => setBigPicture.mutate(true)}
              />
              <NotificationCenter />
              <ScanButton />
            </div>
          </header>
          <DesktopPage />
          <DownloadsBar />
        </div>
      </div>
    </div>
  );
}
