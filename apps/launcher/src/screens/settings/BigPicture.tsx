import type { Settings } from "@patina/bindings/Settings";
import { Badge, Button, Field, Select, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
  AppWindow,
  BedDouble,
  Clock,
  Gamepad2,
  House,
  LogIn,
  MonitorUp,
  Move,
  Ruler,
  ShieldCheck,
  Trash2,
  Users,
  Vibrate,
  Volume2,
} from "lucide-react";
import type { ReactNode } from "react";
import { QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { systemInfoKey, useSetBigPicture, useSystemInfo } from "../../lib/bigPicture";
import { api } from "../../lib/ipc";
import { useBootstrap, useUpdateSettings } from "../../lib/queries";
import { ErrorLine, Swap } from "./motion";

/** Off, then three levels: a slider is hard to set with a controller. */
const LEVELS = [0, 20, 40, 70, 100] as const;

function Section({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  return (
    <section aria-labelledby={id} className="flex flex-col gap-4">
      <h3 id={id} className="font-semibold text-fg">
        {title}
      </h3>
      {children}
    </section>
  );
}

export function BigPictureSettings({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  const setBigPicture = useSetBigPicture();
  const isLinux = useBootstrap().data?.platform === "linux";
  const change = (patch: Partial<Settings>) => update.mutate({ ...settings, ...patch });
  const levelOptions = LEVELS.map((level) => ({
    value: String(level),
    label: t(`big-picture-level-${level}`),
  }));

  return (
    <div className="flex flex-col gap-10">
      <div>
        <Button icon={Gamepad2} onClick={() => setBigPicture.mutate(true)}>
          {t("big-picture-open")}
        </Button>
      </div>
      <Section id="big-picture-start" title={t("big-picture-start")}>
        <Switch
          icon={House}
          label={t("big-picture-home-button")}
          description={t("big-picture-home-button-hint")}
          checked={settings.big_picture_home_button}
          onChange={(checked) => change({ big_picture_home_button: checked })}
        />
        <Switch
          icon={Gamepad2}
          label={t("big-picture-combo")}
          description={t("big-picture-combo-hint")}
          checked={settings.big_picture_combo}
          onChange={(checked) => change({ big_picture_combo: checked })}
        />
        <Switch
          icon={LogIn}
          label={t("big-picture-at-login")}
          description={t("big-picture-at-login-hint")}
          checked={settings.big_picture_at_login}
          onChange={(checked) => change({ big_picture_at_login: checked })}
        />
        <Switch
          icon={MonitorUp}
          label={t("big-picture-new-display")}
          description={t("big-picture-new-display-hint")}
          checked={settings.big_picture_on_new_display}
          onChange={(checked) => change({ big_picture_on_new_display: checked })}
        />
        <Switch
          icon={BedDouble}
          label={t("big-picture-after-sleep")}
          checked={settings.big_picture_after_sleep}
          onChange={(checked) => change({ big_picture_after_sleep: checked })}
        />
      </Section>
      <Section id="big-picture-look" title={t("big-picture-look")}>
        <fieldset className="flex flex-col gap-3">
          <legend className="mb-1 text-fg-muted text-sm">{t("big-picture-card-pill")}</legend>
          <Switch
            icon={Clock}
            label={t("big-picture-card-playtime")}
            checked={settings.big_picture_card_playtime}
            onChange={(checked) => change({ big_picture_card_playtime: checked })}
          />
          <Switch
            icon={ShieldCheck}
            label={t("big-picture-card-age")}
            checked={settings.big_picture_card_age}
            onChange={(checked) => change({ big_picture_card_age: checked })}
          />
          <Switch
            icon={Users}
            label={t("big-picture-card-players")}
            checked={settings.big_picture_card_players}
            onChange={(checked) => change({ big_picture_card_players: checked })}
          />
        </fieldset>
        <Field
          icon={Ruler}
          label={t("big-picture-distance")}
          description={t("big-picture-distance-hint")}
        >
          {(id) => (
            <Select
              id={id}
              value={settings.big_picture_distance}
              onChange={(value) =>
                change({ big_picture_distance: value as Settings["big_picture_distance"] })
              }
              options={[
                { value: "near", label: t("big-picture-distance-near") },
                { value: "normal", label: t("big-picture-distance-normal") },
                { value: "far", label: t("big-picture-distance-far") },
              ]}
            />
          )}
        </Field>
        <Switch
          icon={Move}
          label={t("big-picture-motion")}
          description={t("big-picture-motion-hint")}
          checked={settings.big_picture_motion}
          onChange={(checked) => change({ big_picture_motion: checked })}
        />
        <Field icon={Volume2} label={t("big-picture-sounds")}>
          {(id) => (
            <Select
              id={id}
              value={String(settings.menu_sound_volume)}
              onChange={(value) => change({ menu_sound_volume: Number(value) })}
              options={levelOptions}
            />
          )}
        </Field>
        <Field
          icon={Vibrate}
          label={t("big-picture-rumble")}
          description={t("big-picture-rumble-hint")}
        >
          {(id) => (
            <Select
              id={id}
              value={String(settings.rumble_strength)}
              onChange={(value) => change({ rumble_strength: Number(value) })}
              options={levelOptions}
            />
          )}
        </Field>
      </Section>
      <ErrorLine error={update.error} />
      {isLinux && <LinuxSession />}
    </div>
  );
}

/** The gamescope login session and, for an AppImage, the app menu entries. */
function LinuxSession() {
  const { t } = useI18n();
  const client = useQueryClient();
  const info = useSystemInfo();
  const refresh = () => client.invalidateQueries({ queryKey: systemInfoKey });
  const install = useMutation({ mutationFn: api.installSession, onSuccess: refresh });
  const remove = useMutation({ mutationFn: api.removeSession, onSuccess: refresh });
  const addToMenu = useMutation({ mutationFn: api.addToAppMenu, onSuccess: refresh });

  if (info.isPending) return <Skeleton className="h-40" />;
  if (info.isLoadingError)
    return <QueryError error={info.error} onRetry={() => void info.refetch()} />;
  const { session } = info.data;
  const error = install.error ?? remove.error ?? addToMenu.error;

  return (
    <>
      <Section id="big-picture-session" title={t("big-picture-session")}>
        <p className="text-fg-muted">{t("big-picture-session-hint")}</p>
        {!session.has_gamescope && (
          <p className="text-warning">{t("big-picture-session-no-gamescope")}</p>
        )}
        <div className="flex flex-wrap items-center gap-3">
          <Swap
            id={session.is_installed ? (session.is_current ? "installed" : "other") : "none"}
            className={session.is_installed ? "inline-flex" : "hidden"}
          >
            {session.is_installed && (
              <Badge tone={session.is_current ? "success" : "warning"}>
                {t(
                  session.is_current
                    ? "big-picture-session-installed"
                    : "big-picture-session-other",
                )}
              </Badge>
            )}
          </Swap>
          {(!session.is_installed || !session.is_current) && (
            <Button
              icon={LogIn}
              isLoading={install.isPending}
              disabled={!session.has_gamescope}
              onClick={() => install.mutate()}
            >
              {t("big-picture-session-install")}
            </Button>
          )}
          {session.is_installed && (
            <Button
              variant="secondary"
              icon={Trash2}
              isLoading={remove.isPending}
              onClick={() => remove.mutate()}
            >
              {t("big-picture-session-remove")}
            </Button>
          )}
        </div>
      </Section>
      {info.data.is_appimage && (
        <Section id="big-picture-menu" title={t("big-picture-menu")}>
          <p className="text-fg-muted">
            {t(info.data.is_steam_deck ? "big-picture-menu-hint-deck" : "big-picture-menu-hint")}
          </p>
          <div>
            <Button
              variant="secondary"
              icon={AppWindow}
              isLoading={addToMenu.isPending}
              onClick={() => addToMenu.mutate()}
            >
              {t(
                info.data.has_app_menu_entries ? "big-picture-menu-update" : "big-picture-menu-add",
              )}
            </Button>
          </div>
        </Section>
      )}
      <ErrorLine error={error} />
    </>
  );
}
