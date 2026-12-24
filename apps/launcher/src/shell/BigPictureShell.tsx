import { cx, Logo, SelectionMark } from "@patina/ui";
import { type LucideIcon, Minimize2, Power } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { NavLink, Outlet, useLocation } from "react-router";
import { ButtonGlyph, type GlyphButton } from "../components/ButtonGlyph";
import { useI18n } from "../i18n/I18nProvider";
import { LaunchOverlay } from "../launch/LaunchOverlay";
import { useBigPicture, useSetBigPicture } from "../lib/bigPicture";
import { useEntranceOnce } from "../lib/entrances";
import { useGamepadAction, useGamepadActionLabels } from "../lib/gamepadActions";
import { useScrollMemory } from "../lib/scrollMemory";
import { DepotLinkPrompt } from "./DepotLinkPrompt";
import { DiscordLoginResult } from "./DiscordLoginResult";
import { FocusCursor } from "./FocusCursor";
import { HeroStage } from "./HeroStage";
import { LaunchStatus } from "./LaunchStatus";
import { useSlidingItems } from "./motion";
import { NotificationCenter } from "./NotificationCenter";
import { type NavItem, tabIndex } from "./navItems";
import { OnScreenKeyboard } from "./OnScreenKeyboard";
import { PowerMenu } from "./PowerMenu";
import { ProfileMenu } from "./ProfileMenu";
import { SearchBox } from "./SearchBox";
import { TrackingPaused } from "./TrackingPaused";
import { UpdatePrompt } from "./UpdatePrompt";

const CLOCK_TICK_MS = 15_000;

function Clock() {
  const { locale } = useI18n();
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), CLOCK_TICK_MS);
    return () => window.clearInterval(timer);
  }, []);
  return (
    <time
      dateTime={now.toISOString()}
      className="shrink-0 font-semibold text-2xl text-fg tabular-nums"
    >
      {now.toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" })}
    </time>
  );
}

/** An icon button of the top bar, sized to be read and pressed from the sofa. */
function BarButton({
  icon: Icon,
  label,
  hint = label,
  onClick,
}: {
  icon: LucideIcon;
  label: string;
  hint?: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={hint}
      onClick={onClick}
      className="flex size-14 shrink-0 items-center justify-center rounded-md text-fg-muted outline-none hover:bg-surface-hover hover:text-fg"
    >
      <Icon aria-hidden size="1.75rem" />
    </button>
  );
}

function Hint({ button, label }: { button: GlyphButton; label: string }) {
  return (
    <span className="fade-in flex items-center gap-2">
      <ButtonGlyph button={button} />
      <span>{label}</span>
    </span>
  );
}

/** The buttons that do something here, as printed on the controller in use. */
function HintBar() {
  const { t } = useI18n();
  const labels = useGamepadActionLabels();
  return (
    <footer className="flex h-14 shrink-0 items-center justify-end gap-6 border-border border-t bg-surface/85 px-8 text-fg-muted will-change-transform">
      <Hint button="a" label={t("big-picture-hint-select")} />
      <Hint button="b" label={t("big-picture-hint-back")} />
      {/* Keyed by label: a hint fades in when it changes, not when the screen renders. */}
      {labels.x && <Hint key={`x-${labels.x}`} button="x" label={labels.x} />}
      {labels.y && <Hint key={`y-${labels.y}`} button="y" label={labels.y} />}
      {labels.start && <Hint key={`start-${labels.start}`} button="start" label={labels.start} />}
    </footer>
  );
}

/** Presses the search button, which opens the on-screen keyboard. */
function openSearch() {
  document.querySelector<HTMLButtonElement>("[data-open-search]")?.click();
}

/**
 * Big Picture: the same screens under a 10-foot frame. Tabs across the top
 * (the shoulder buttons move between them), the controller's buttons along
 * the bottom, and the on-screen keyboard and power menu on top.
 */
export function BigPictureShell({ items }: { items: NavItem[] }) {
  const { t } = useI18n();
  const [isPowerOpen, setIsPowerOpen] = useState(false);
  const setBigPicture = useSetBigPicture();
  const isSession = useBigPicture().data?.is_session ?? false;
  const navRef = useRef<HTMLElement>(null);
  const { pathname } = useLocation();
  const current = items[tabIndex(items, pathname)]?.to ?? "";
  // The current tab opens to show its name, so its neighbours move aside.
  const navKey = [current, ...items.map(({ to, label }) => to + label)].join(" ");
  useSlidingItems(navRef, navKey);
  useGamepadAction("y", t("big-picture-hint-search"), openSearch);
  useGamepadAction("start", t("big-picture-hint-power"), () => setIsPowerOpen(true));

  const mainRef = useRef<HTMLElement>(null);
  useEntranceOnce(mainRef, `big-picture ${pathname}`);
  useScrollMemory(mainRef, "big-picture");

  // As on the desktop, each region keeps one layer for good (lib/entrances.ts).
  return (
    <div className="flex h-full flex-col">
      <HeroStage />
      <DepotLinkPrompt />
      <DiscordLoginResult />
      <UpdatePrompt />
      {/* Above the page, which has a layer too: the search results, notifications and
          the profile menu open over it. */}
      <header className="@container relative z-10 flex h-22 min-w-0 shrink-0 items-center gap-4 border-border border-b bg-surface/85 px-8 will-change-transform">
        {/* In rem, so it grows with the bar on a TV. */}
        <Logo variant="mark" className="size-14" />
        <nav
          ref={navRef}
          data-selection-track
          aria-label={t("nav-label")}
          className="relative isolate flex items-center gap-2"
        >
          <ButtonGlyph button="lb" />
          <ul className="flex items-center gap-1">
            {items.map(({ to, label, icon: Icon }) => (
              <li key={to}>
                <NavLink
                  to={to}
                  end={to === "/"}
                  title={label}
                  className={({ isActive }) =>
                    cx(
                      "relative flex h-11 items-center rounded-md px-4 outline-none transition-colors duration-(--duration-fast) ease-standard",
                      isActive ? "text-fg" : "text-fg-muted hover:bg-surface-hover hover:text-fg",
                    )
                  }
                >
                  {({ isActive }) => (
                    <>
                      {isActive && <SelectionMark axis="x" followsItem />}
                      <span data-slide={to} className="flex items-center gap-2">
                        <Icon
                          aria-hidden
                          data-nav-icon
                          size="1.375rem"
                          weight={isActive ? "fill" : "regular"}
                          className={isActive ? "text-accent" : undefined}
                        />
                        {/* Only the current tab names itself, like a console, and only
                            where the bar has room: the page shows its title anyway. */}
                        <span className={isActive ? "fade-in @max-[62rem]:sr-only" : "sr-only"}>
                          {label}
                        </span>
                      </span>
                    </>
                  )}
                </NavLink>
              </li>
            ))}
          </ul>
          <span data-slide="rb" className="flex">
            <ButtonGlyph button="rb" />
          </span>
        </nav>
        <div className="ml-auto flex min-w-0 flex-1 items-center justify-end gap-3">
          <TrackingPaused />
          <SearchBox />
          <NotificationCenter size="lg" />
          <ProfileMenu opens="down" />
          <Clock />
          {!isSession && (
            <BarButton
              icon={Minimize2}
              label={t("big-picture-leave")}
              hint={t("big-picture-leave-hint")}
              onClick={() => setBigPicture.mutate(false)}
            />
          )}
          <BarButton icon={Power} label={t("power-title")} onClick={() => setIsPowerOpen(true)} />
        </div>
      </header>
      <main
        ref={mainRef}
        id="main"
        data-page="whole"
        className="no-scrollbars min-h-0 flex-1 overflow-y-auto will-change-[transform,opacity]"
      >
        <div className="h-full will-change-transform">
          <Outlet />
        </div>
      </main>
      <LaunchStatus />
      <HintBar />
      <OnScreenKeyboard />
      <PowerMenu isOpen={isPowerOpen} onClose={() => setIsPowerOpen(false)} />
      <LaunchOverlay trigger="big-picture" />
      <FocusCursor />
    </div>
  );
}
