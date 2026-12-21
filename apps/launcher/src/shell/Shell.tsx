import { cx, Logo } from "@patina/ui";
import { Compass, Download, House, Inbox, Library, type LucideIcon, Settings } from "lucide-react";
import { useEffect } from "react";
import { NavLink, Outlet, useNavigate } from "react-router";
import { useT } from "../i18n/I18nProvider";
import { installGamepadNavigation } from "../lib/gamepad";
import { useBackendEvents, useDepotStatus } from "../lib/queries";
import { installKeyboardNavigation } from "../lib/spatialNavigation";
import { Backdrop } from "./Backdrop";
import { DepotLinkPrompt } from "./DepotLinkPrompt";
import { NotificationCenter } from "./NotificationCenter";
import { ProfileMenu } from "./ProfileMenu";
import { ScanButton } from "./ScanButton";
import { SearchBox } from "./SearchBox";

type NavItem = { to: string; label: string; icon: LucideIcon };

export function Shell() {
  const t = useT();
  const navigate = useNavigate();
  useBackendEvents();
  const depot = useDepotStatus();
  useEffect(() => installKeyboardNavigation(), []);
  useEffect(() => installGamepadNavigation(() => navigate(-1)), [navigate]);

  const items: NavItem[] = [
    { to: "/", label: t("nav-home"), icon: House },
    { to: "/discover", label: t("nav-discover"), icon: Compass },
    { to: "/library", label: t("nav-library"), icon: Library },
    { to: "/downloads", label: t("nav-downloads"), icon: Download },
    // Requests go to the Depot owner, so they need a linked Depot.
    ...(depot.data?.is_linked ? [{ to: "/requests", label: t("nav-requests"), icon: Inbox }] : []),
    { to: "/settings", label: t("nav-settings"), icon: Settings },
  ];

  return (
    <div className="relative isolate flex h-full">
      <Backdrop />
      <DepotLinkPrompt />
      <nav
        aria-label={t("nav-label")}
        className="flex w-16 shrink-0 flex-col border-border border-r bg-surface/85 lg:w-56"
      >
        <div className="flex h-14 items-center px-4">
          <Logo className="hidden lg:inline-flex" />
          <Logo variant="mark" className="lg:hidden" />
        </div>
        <ul className="flex flex-1 flex-col gap-1 px-2 py-2">
          {items.map(({ to, label, icon: Icon }) => (
            <li key={to}>
              <NavLink
                to={to}
                end={to === "/"}
                title={label}
                className={({ isActive }) =>
                  cx(
                    "flex h-10 items-center gap-3 rounded-md px-3 outline-none focus-visible:ring-2 focus-visible:ring-focus",
                    isActive
                      ? "bg-surface-raised text-fg"
                      : "text-fg-muted hover:bg-surface-hover hover:text-fg",
                  )
                }
              >
                {({ isActive }) => (
                  <>
                    <Icon aria-hidden size={18} className={isActive ? "text-accent" : undefined} />
                    <span className="hidden truncate lg:inline">{label}</span>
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
            <NotificationCenter />
            <ScanButton />
          </div>
        </header>
        <main id="main" className="min-h-0 flex-1 overflow-y-auto">
          <Outlet />
        </main>
      </div>
    </div>
  );
}
