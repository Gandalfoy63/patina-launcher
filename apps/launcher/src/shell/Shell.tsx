import { cx, IconButton, Logo } from "@patina/ui";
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
import { installGamepadNavigation } from "../lib/gamepad";
import {
  useBackendEvents,
  useBootstrap,
  useChatStatus,
  useDepotStatus,
  useGroups,
  useThemes,
} from "../lib/queries";
import { installKeyboardNavigation } from "../lib/spatialNavigation";
import { useActivityReport } from "../lib/useActivityReport";
import { useAppearance } from "../lib/useAppearance";
import { useTenFoot } from "../lib/useTenFoot";
import { Backdrop } from "./Backdrop";
import { BigPictureShell } from "./BigPictureShell";
import { DepotLinkPrompt } from "./DepotLinkPrompt";
import { DiscordLoginResult } from "./DiscordLoginResult";
import { DownloadsBar } from "./DownloadsBar";
import { NotificationCenter } from "./NotificationCenter";
import {
  ChatIcon,
  DiscoverIcon,
  DownloadsIcon,
  FriendsIcon,
  GroupsIcon,
  HomeIcon,
  LibraryIcon,
  type NavIcon,
  RequestsIcon,
  SettingsIcon,
} from "./navIcons";
import { ProfileMenu } from "./ProfileMenu";
import { ScanButton } from "./ScanButton";
import { SearchBox } from "./SearchBox";
import { TrackingPaused } from "./TrackingPaused";

/** Above this, a sidebar count shows "9+". */
const MAX_NAV_COUNT = 9;

export type NavItem = {
  to: string;
  label: string;
  icon: NavIcon;
  /** Unread or waiting items, shown beside the label. */
  count?: number;
};

/** The tab a path belongs to: the longest matching prefix, Home only for "/". */
function tabIndex(items: NavItem[], path: string): number {
  let best = -1;
  items.forEach(({ to }, index) => {
    const isMatch = to === "/" ? path === "/" : path === to || path.startsWith(`${to}/`);
    if (isMatch && (best === -1 || to.length > (items[best]?.to.length ?? 0))) best = index;
  });
  return best;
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

  if (isBigPicture) return <BigPictureShell items={items} />;

  return (
    <div className="relative isolate flex h-full">
      <Backdrop />
      <DepotLinkPrompt />
      <DiscordLoginResult />
      <nav
        aria-label={t("nav-label")}
        className="flex w-16 shrink-0 flex-col border-border border-r bg-surface/85 lg:w-56"
      >
        <div className="flex h-14 items-center px-4">
          <Logo size={36} className="hidden lg:inline-flex" />
          <Logo variant="mark" size={32} className="lg:hidden" />
        </div>
        <ul className="flex flex-1 flex-col gap-1 px-2 py-2">
          {items.map(({ to, label, icon: Icon, count }) => (
            <li key={to}>
              <NavLink
                to={to}
                end={to === "/"}
                title={label}
                className={({ isActive }) =>
                  cx(
                    "flex h-10 items-center gap-3 rounded-md px-3 outline-none transition-colors duration-(--duration-fast) ease-standard focus-visible:ring-2 focus-visible:ring-focus",
                    isActive
                      ? "bg-surface-raised text-fg"
                      : "text-fg-muted hover:bg-surface-hover hover:text-fg",
                  )
                }
              >
                {({ isActive }) => (
                  <>
                    <Icon
                      aria-hidden
                      size={20}
                      weight={isActive ? "fill" : "regular"}
                      className={cx("shrink-0", isActive && "text-accent")}
                    />
                    <span className="hidden truncate lg:inline">{label}</span>
                    {count ? (
                      <span className="ml-auto rounded-sm bg-accent px-1.5 text-on-accent text-xs tabular-nums">
                        <span className="sr-only">{t("nav-unread", { count })}</span>
                        <span aria-hidden>
                          {count > MAX_NAV_COUNT ? `${MAX_NAV_COUNT}+` : count}
                        </span>
                      </span>
                    ) : null}
                  </>
                )}
              </NavLink>
            </li>
          ))}
        </ul>
        <ProfileMenu />
      </nav>
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex h-14 shrink-0 items-center justify-between gap-3 border-border border-b bg-surface/60 px-6">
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
        <main id="main" data-page className="min-h-0 flex-1 overflow-y-auto">
          <Outlet />
        </main>
        <DownloadsBar />
      </div>
    </div>
  );
}
