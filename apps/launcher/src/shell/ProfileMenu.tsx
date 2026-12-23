import { cx } from "@patina/ui";
import { BarChart3, Check, ChevronUp, Fingerprint, UserRound, Users } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Link } from "react-router";
import { Avatar } from "../components/Avatar";
import { useProfileSwitch } from "../components/ProfileSwitch";
import { useT } from "../i18n/I18nProvider";
import { useBootstrap, useDepotStatus, useMySocial } from "../lib/queries";

const ITEM =
  "flex w-full items-center gap-3 rounded-md px-3 text-left text-fg-muted outline-none hover:bg-surface-hover hover:text-fg focus-visible:ring-2 focus-visible:ring-focus";

/**
 * The active profile, with the profile's stats and taste and the other
 * profiles to switch to. At the bottom of the sidebar it opens upward; in Big
 * Picture's top bar it opens downward. Escape, a click outside or moving
 * focus out of it closes it.
 */
export function ProfileMenu({ opens = "up" }: { opens?: "up" | "down" }) {
  const isDown = opens === "down";
  const item = cx(ITEM, isDown ? "h-12" : "h-9");
  const iconSize = isDown ? "1.375rem" : 16;
  const t = useT();
  const bootstrap = useBootstrap();
  const isLinked = useDepotStatus().data?.is_linked ?? false;
  const me = useMySocial(isLinked).data?.profile.person;
  const [isOpen, setIsOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const profiles = bootstrap.data?.profiles ?? [];
  const active = profiles.find((profile) => profile.id === bootstrap.data?.active_profile_id);
  const profileSwitch = useProfileSwitch(active);

  useEffect(() => {
    if (!isOpen) return;
    menuRef.current?.querySelector<HTMLElement>("a, button")?.focus();
    const closeOutside = (event: Event) => {
      if (!rootRef.current?.contains(event.target as Node)) setIsOpen(false);
    };
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      setIsOpen(false);
      buttonRef.current?.focus();
    };
    document.addEventListener("pointerdown", closeOutside);
    // Keyboard and controller users leave it by moving focus away.
    document.addEventListener("focusin", closeOutside);
    document.addEventListener("keydown", closeOnEscape, true);
    return () => {
      document.removeEventListener("pointerdown", closeOutside);
      document.removeEventListener("focusin", closeOutside);
      document.removeEventListener("keydown", closeOnEscape, true);
    };
  }, [isOpen]);

  if (!active) return null;
  const close = () => setIsOpen(false);

  return (
    // While open, arrows and the controller stay within the menu and its button.
    <div
      ref={rootRef}
      data-focus-scope={isOpen ? "" : undefined}
      className={cx("relative", isDown ? "z-30 min-w-14 max-w-52" : "border-border border-t p-2")}
    >
      {isOpen && (
        <div
          id="profile-menu"
          ref={menuRef}
          className={cx(
            "pop-in absolute flex min-w-48 flex-col gap-1 rounded-md border border-border bg-surface-raised p-1 shadow-overlay",
            isDown
              ? "top-full right-0 mt-2 w-64 origin-top-right"
              : "[--motion-pop-y:4px] right-2 bottom-full left-2 mb-1 origin-bottom",
          )}
        >
          {me && (
            <Link to={`/people/${me.id}`} className={item} onClick={close}>
              <UserRound aria-hidden size={iconSize} />
              {t("nav-my-profile")}
            </Link>
          )}
          <Link to="/stats" className={item} onClick={close}>
            <BarChart3 aria-hidden size={iconSize} />
            {t("nav-stats")}
          </Link>
          <Link to="/discover?tab=taste" className={item} onClick={close}>
            <Fingerprint aria-hidden size={iconSize} />
            {t("discover-tab-taste")}
          </Link>
          {profiles.length > 1 && <div className="my-1 border-border border-t" />}
          {profiles.length > 1 &&
            profiles.map((profile) => (
              <button
                key={profile.id}
                type="button"
                className={cx(item, profile.id === active.id && "text-fg")}
                aria-current={profile.id === active.id}
                onClick={() => {
                  close();
                  if (profile.id !== active.id) profileSwitch.switchTo(profile);
                }}
              >
                {profile.id === active.id ? (
                  <Check aria-hidden size={iconSize} className="text-accent" />
                ) : (
                  <UserRound aria-hidden size={iconSize} />
                )}
                <span className="truncate">{profile.name}</span>
              </button>
            ))}
          <div className="my-1 border-border border-t" />
          <Link to="/settings?tab=profiles" className={item} onClick={close}>
            <Users aria-hidden size={iconSize} />
            {t("nav-manage-profiles")}
          </Link>
        </div>
      )}
      <button
        ref={buttonRef}
        type="button"
        aria-expanded={isOpen}
        aria-controls="profile-menu"
        title={active.name}
        onClick={() => setIsOpen(!isOpen)}
        className={cx(
          "flex w-full items-center gap-3 rounded-md outline-none hover:bg-surface-hover hover:text-fg focus-visible:ring-2 focus-visible:ring-focus",
          isDown
            ? "h-14 overflow-hidden border border-border-strong bg-surface-raised px-4 text-fg"
            : "h-10 px-3 text-fg-muted",
        )}
      >
        {me ? (
          <Avatar person={me} size="sm" className={isDown ? "size-9 text-base" : undefined} />
        ) : (
          <UserRound aria-hidden size={isDown ? "1.625rem" : 18} className="shrink-0" />
        )}
        <span
          key={active.id}
          className="fade-in hidden min-w-0 flex-1 truncate text-left lg:inline"
        >
          {active.name}
        </span>
        <ChevronUp
          aria-hidden
          size={isDown ? "1.125rem" : 14}
          className={cx(
            "hidden shrink-0 transition-transform duration-(--duration-base) ease-standard lg:inline",
            !isOpen && "rotate-180",
          )}
        />
      </button>
      {profileSwitch.dialog}
    </div>
  );
}
