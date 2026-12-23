import { cx, IconButton, Logo, SelectionMark } from "@patina/ui";
import { Minimize2, Power } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { NavLink, Outlet, useLocation } from "react-router";
import { ButtonGlyph, type GlyphButton } from "../components/ButtonGlyph";
import { useI18n } from "../i18n/I18nProvider";
import { LaunchOverlay } from "../launch/LaunchOverlay";
import { useBigPicture, useSetBigPicture } from "../lib/bigPicture";
import { useEntranceOnce } from "../lib/entrances";
import { TEXT_ENTRY_EVENT } from "../lib/gamepad";
import { useGamepadAction, useGamepadActionLabels } from "../lib/gamepadActions";
import { useScrollMemory } from "../lib/scrollMemory";
import { DepotLinkPrompt } from "./DepotLinkPrompt";
import { DiscordLoginResult } from "./DiscordLoginResult";
import { FocusCursor } from "./FocusCursor";
import { HeroStage } from "./HeroStage";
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
    <time dateTime={now.toISOString()} className="text-fg-muted tabular-nums">
      {now.toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" })}
    </time>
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

/** Focuses the search field and opens the on-screen keyboard on it. */
function openSearch() {
  const field = document.querySelector<HTMLInputElement>("header input");
  if (!field) return;
  field.focus();
  window.dispatchEvent(new CustomEvent(TEXT_ENTRY_EVENT, { detail: field }));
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
      <header className="relative z-10 flex h-20 min-w-0 shrink-0 items-center gap-4 border-border border-b bg-surface/85 px-8 will-change-transform">
        <Logo variant="mark" />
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
                        {/* Only the current tab names itself, like a console: the bar fits any width. */}
                        <span className={isActive ? "fade-in" : "sr-only"}>{label}</span>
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
        <div className="ml-auto flex items-center gap-4">
          <TrackingPaused />
          <SearchBox />
          <NotificationCenter />
          <div className="w-44">
            <ProfileMenu opens="down" />
          </div>
          <Clock />
          {!isSession && (
            <IconButton
              icon={Minimize2}
              label={t("big-picture-leave")}
              title={t("big-picture-leave-hint")}
              variant="ghost"
              onClick={() => setBigPicture.mutate(false)}
            />
          )}
          <IconButton
            icon={Power}
            label={t("power-title")}
            variant="ghost"
            onClick={() => setIsPowerOpen(true)}
          />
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
      <HintBar />
      <OnScreenKeyboard />
      <PowerMenu isOpen={isPowerOpen} onClose={() => setIsPowerOpen(false)} />
      <LaunchOverlay trigger="big-picture" />
      <FocusCursor />
    </div>
  );
}
