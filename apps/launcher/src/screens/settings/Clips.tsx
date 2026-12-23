import type { RecorderStatus } from "@patina/bindings/RecorderStatus";
import type { Settings } from "@patina/bindings/Settings";
import { Button, Field, Input, Select, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  AudioLines,
  ChartColumn,
  CircleCheck,
  Clapperboard,
  Download,
  Gauge,
  Keyboard,
  Layers,
  Timer,
  TriangleAlert,
  Trophy,
} from "lucide-react";
import { useState } from "react";
import { QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { api } from "../../lib/ipc";
import { keys, useBootstrap, useUpdateSettings } from "../../lib/queries";
import { ErrorLine, SavedMark, Swap } from "./motion";

const LENGTHS = [15, 30, 60, 120, 300];

/** The in-game overlay, and the replay buffer: off until turned on, with its recorder, length and triggers. */
export function ClipsSettings({ settings }: { settings: Settings }) {
  return (
    <div className="flex max-w-2xl flex-col gap-10">
      <OverlaySettings settings={settings} />
      <SplitHotkeySettings settings={settings} />
      <PerformanceSettings settings={settings} />
      <ClipSettings settings={settings} />
    </div>
  );
}

/** The overlay over a running game, opened by its shortcut or the Home button. */
function OverlaySettings({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  const [hotkey, setHotkey] = useState(settings.overlay_hotkey);
  const [isSaved, setIsSaved] = useState(false);
  return (
    <section aria-labelledby="overlay-settings" className="flex flex-col gap-4">
      <h2 id="overlay-settings" className="font-semibold text-fg text-lg">
        {t("overlay-settings")}
      </h2>
      <p className="text-fg-muted">{t("overlay-settings-hint")}</p>
      <Switch
        icon={Layers}
        label={t("overlay-enabled")}
        checked={settings.overlay_enabled}
        onChange={(checked) => update.mutate({ ...settings, overlay_enabled: checked })}
      />
      <form
        className="flex flex-col gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          setIsSaved(false);
          update.mutate(
            { ...settings, overlay_hotkey: hotkey.trim() },
            { onSuccess: () => setIsSaved(true) },
          );
        }}
      >
        <Field icon={Keyboard} label={t("overlay-hotkey")} description={t("overlay-hotkey-hint")}>
          {(id) => (
            <Input
              id={id}
              value={hotkey}
              onChange={(event) => {
                setHotkey(event.target.value);
                setIsSaved(false);
              }}
            />
          )}
        </Field>
        <div className="flex items-center gap-3">
          <Button type="submit" variant="secondary">
            {t("action-save")}
          </Button>
          <SavedMark isSaved={isSaved} />
        </div>
      </form>
      <ErrorLine error={update.error} />
    </section>
  );
}

/** The speedrun timer's start-or-split shortcut, off until set. */
function SplitHotkeySettings({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  const [hotkey, setHotkey] = useState(settings.split_hotkey);
  const [isSaved, setIsSaved] = useState(false);
  return (
    <section aria-labelledby="split-hotkey-settings" className="flex flex-col gap-4">
      <h2 id="split-hotkey-settings" className="font-semibold text-fg text-lg">
        {t("speedrun-settings")}
      </h2>
      <form
        className="flex flex-col gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          setIsSaved(false);
          update.mutate(
            { ...settings, split_hotkey: hotkey.trim() },
            { onSuccess: () => setIsSaved(true) },
          );
        }}
      >
        <Field icon={Keyboard} label={t("speedrun-hotkey")} description={t("speedrun-hotkey-hint")}>
          {(id) => (
            <Input
              id={id}
              value={hotkey}
              placeholder="Alt+F8"
              onChange={(event) => {
                setHotkey(event.target.value);
                setIsSaved(false);
              }}
            />
          )}
        </Field>
        <div className="flex items-center gap-3">
          <Button type="submit" variant="secondary">
            {t("action-save")}
          </Button>
          <SavedMark isSaved={isSaved} />
        </div>
      </form>
      <ErrorLine error={update.error} />
    </section>
  );
}

/** MangoHud on Linux: the frame rate overlay and session reports, off until turned on. */
function PerformanceSettings({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const update = useUpdateSettings();
  const tools = useQuery({ queryKey: keys.performanceTools, queryFn: api.getPerformanceTools });
  const install = useMutation({
    mutationFn: api.installMangohud,
    onSuccess: (data) => client.setQueryData(keys.performanceTools, data),
  });
  const isLinux = useBootstrap().data?.platform === "linux";
  // Known before the answer where MangoHud cannot run: no section that shows, then goes.
  if (tools.data ? !tools.data.is_supported : tools.isPending && !isLinux) return null;
  const copy = tools.data?.mangohud;
  return (
    <section aria-labelledby="performance-settings" className="flex flex-col gap-4">
      <h2 id="performance-settings" className="font-semibold text-fg text-lg">
        {t("performance-settings")}
      </h2>
      <p className="text-fg-muted">{t("performance-settings-hint")}</p>
      {tools.isPending && <Skeleton className="h-10" />}
      {tools.isLoadingError && (
        <QueryError error={tools.error} onRetry={() => void tools.refetch()} />
      )}
      {copy && copy.kind !== "missing" && (
        <p className="fade-in flex items-center gap-2 text-fg" role="status">
          <CircleCheck aria-hidden size={16} className="text-success" />
          {copy.kind === "system"
            ? t("performance-mangohud-system")
            : t("performance-mangohud-patina", { version: copy.version })}
        </p>
      )}
      {copy?.kind === "missing" && tools.data && (
        <div className="fade-in flex flex-col gap-2">
          <p className="flex items-center gap-2 text-fg">
            <TriangleAlert aria-hidden size={16} className="text-warning" />
            {t("performance-mangohud-missing")}
          </p>
          <Button
            variant="primary"
            icon={Download}
            className="self-start"
            isLoading={install.isPending}
            onClick={() => install.mutate()}
          >
            {t("performance-mangohud-install", { version: tools.data.mangohud_version })}
          </Button>
        </div>
      )}
      <ErrorLine error={install.error} />
      <Switch
        icon={Gauge}
        label={t("performance-overlay")}
        description={t("performance-overlay-hint")}
        checked={settings.performance_overlay}
        onChange={(checked) => update.mutate({ ...settings, performance_overlay: checked })}
      />
      <Switch
        icon={ChartColumn}
        label={t("performance-reports-setting")}
        description={t("performance-reports-setting-hint")}
        checked={settings.performance_reports}
        onChange={(checked) => update.mutate({ ...settings, performance_reports: checked })}
      />
      <ErrorLine error={update.error} />
    </section>
  );
}

function ClipSettings({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  const [hotkey, setHotkey] = useState(settings.clip_hotkey);
  const [isSaved, setIsSaved] = useState(false);
  const change = (patch: Partial<Settings>) => update.mutate({ ...settings, ...patch });
  return (
    <section aria-labelledby="clip-settings" className="flex flex-col gap-6">
      <h2 id="clip-settings" className="font-semibold text-fg text-lg">
        {t("settings-clips")}
      </h2>
      <p className="text-fg-muted">{t("clips-hint")}</p>
      <Recorder />
      <Switch
        icon={Clapperboard}
        label={t("clips-enabled")}
        description={t("clips-enabled-hint")}
        checked={settings.clips_enabled}
        onChange={(checked) => change({ clips_enabled: checked })}
      />
      <Field icon={Timer} label={t("clips-length")}>
        {(id) => (
          <Select
            id={id}
            value={String(settings.clip_seconds)}
            onChange={(value) => change({ clip_seconds: Number(value) })}
            options={LENGTHS.map((seconds) => ({
              value: String(seconds),
              label: t("clips-seconds", { count: seconds }),
            }))}
          />
        )}
      </Field>
      <Switch
        icon={Trophy}
        label={t("clips-on-achievement")}
        description={t("clips-on-achievement-hint")}
        checked={settings.clip_on_achievement}
        onChange={(checked) => change({ clip_on_achievement: checked })}
      />
      <Switch
        icon={AudioLines}
        label={t("clips-audio")}
        description={t("clips-audio-hint")}
        checked={settings.clip_audio}
        onChange={(checked) => change({ clip_audio: checked })}
      />
      <form
        className="flex flex-col gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          setIsSaved(false);
          update.mutate(
            { ...settings, clip_hotkey: hotkey.trim() },
            { onSuccess: () => setIsSaved(true) },
          );
        }}
      >
        <Field icon={Keyboard} label={t("clips-hotkey")} description={t("clips-hotkey-hint")}>
          {(id) => (
            <Input
              id={id}
              value={hotkey}
              onChange={(event) => {
                setHotkey(event.target.value);
                setIsSaved(false);
              }}
            />
          )}
        </Field>
        <div className="flex items-center gap-3">
          <Button type="submit" variant="secondary">
            {t("action-save")}
          </Button>
          <SavedMark isSaved={isSaved} />
        </div>
      </form>
      <ErrorLine error={update.error} />
    </section>
  );
}

function Recorder() {
  const { t } = useI18n();
  const client = useQueryClient();
  const status = useQuery({ queryKey: keys.recorder, queryFn: api.getRecorderStatus });
  const install = useMutation({
    mutationFn: api.installFfmpeg,
    onSuccess: (next) => client.setQueryData(keys.recorder, next),
  });
  if (status.isPending) return <Skeleton className="h-20" />;
  if (status.isLoadingError) {
    return <QueryError error={status.error} onRetry={() => void status.refetch()} />;
  }
  return (
    <section
      aria-labelledby="clips-recorder"
      className="fade-in flex flex-col gap-2 rounded-md border border-border bg-surface p-4"
    >
      <h3 id="clips-recorder" className="font-semibold text-fg">
        {t("clips-recorder")}
      </h3>
      <Swap id={status.data.kind} as="div" arrival="fade-in" className="block">
        <RecorderLine status={status.data} />
      </Swap>
      {status.data.kind === "missing" && status.data.can_install && (
        <Button
          variant="secondary"
          icon={Download}
          className="self-start"
          isLoading={install.isPending}
          onClick={() => install.mutate()}
        >
          {t("clips-install-ffmpeg")}
        </Button>
      )}
      <ErrorLine error={install.error} />
    </section>
  );
}

function RecorderLine({ status }: { status: RecorderStatus }) {
  const { t } = useI18n();
  if (status.kind === "missing") {
    return (
      <p className="flex items-start gap-2 text-fg-muted">
        <TriangleAlert aria-hidden size={16} className="mt-0.5 shrink-0 text-warning" />
        {t(status.can_install ? "clips-missing-windows" : "clips-missing-linux")}
      </p>
    );
  }
  const label =
    status.kind === "ffmpeg"
      ? t(status.is_patina ? "clips-ffmpeg-patina" : "clips-ffmpeg-system")
      : t(status.is_flatpak ? "clips-gsr-flatpak" : "clips-gsr-system");
  return (
    <p className="flex items-center gap-2 text-fg">
      <CircleCheck aria-hidden size={16} className="shrink-0 text-success" />
      {label}
    </p>
  );
}
