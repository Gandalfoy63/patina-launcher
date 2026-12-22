import { cx, IconButton, Logo } from "@patina/ui";
import { Minimize2, Power } from "lucide-react";
import { useEffect, useState } from "react";
import { NavLink, Outlet } from "react-router";
import { ButtonGlyph, type GlyphButton } from "../components/ButtonGlyph";
import { useI18n } from "../i18n/I18nProvider";
import { LaunchOverlay } from "../launch/LaunchOverlay";
import { useBigPicture, useSetBigPicture } from "../lib/bigPicture";
import { TEXT_ENTRY_EVENT } from "../lib/gamepad";
import { useGamepadAction, useGamepadActionLabels } from "../lib/gamepadActions";
import { Backdrop } from "./Backdrop";
import { DepotLinkPrompt } from "./DepotLinkPrompt";
import { DiscordLoginResult } from "./DiscordLoginResult";
import { NotificationCenter } from "./NotificationCenter";
import { OnScreenKeyboard } from "./OnScreenKeyboard";
import { PowerMenu } from "./PowerMenu";
import { ProfileMenu } from "./ProfileMenu";
import { SearchBox } from "./SearchBox";
import type { NavItem } from "./Shell";
import { TrackingPaused } from "./TrackingPaused";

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
    <span className="flex items-center gap-2">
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
    <footer className="flex h-14 shrink-0 items-center justify-end gap-6 border-border border-t bg-surface/85 px-8 text-fg-muted">
      <Hint button="a" label={t("big-picture-hint-select")} />
      <Hint button="b" label={t("big-picture-hint-back")} />
      {labels.x && <Hint button="x" label={labels.x} />}
      {labels.y && <Hint button="y" label={labels.y} />}
      {labels.start && <Hint button="start" label={labels.start} />}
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
  useGamepadAction("y", t("big-picture-hint-search"), openSearch);
  useGamepadAction("start", t("big-picture-hint-power"), () => setIsPowerOpen(true));

  return (
    <div className="relative isolate flex h-full flex-col">
      <Backdrop />
      <DepotLinkPrompt />
      <DiscordLoginResult />
      <header className="flex h-20 min-w-0 shrink-0 items-center gap-4 border-border border-b bg-surface/85 px-8">
        <Logo variant="mark" />
        <nav aria-label={t("nav-label")} className="flex items-center gap-2">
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
                      "flex h-11 items-center gap-2 rounded-md px-4 outline-none",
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
                        size={22}
                        weight={isActive ? "fill" : "regular"}
                        className={isActive ? "text-accent" : undefined}
                      />
                      {/* Only the current tab names itself, like a console: the bar fits any width. */}
                      <span className={isActive ? undefined : "sr-only"}>{label}</span>
                    </>
                  )}
                </NavLink>
              </li>
            ))}
          </ul>
          <ButtonGlyph button="rb" />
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
      <main id="main" data-page className="min-h-0 flex-1 overflow-y-auto">
        <Outlet />
      </main>
      <HintBar />
      <OnScreenKeyboard />
      <PowerMenu isOpen={isPowerOpen} onClose={() => setIsPowerOpen(false)} />
      <LaunchOverlay trigger="big-picture" />
    </div>
  );
}
