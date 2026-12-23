import type { Settings } from "@patina/bindings/Settings";
import { Badge, Button, EmptyState, Field, Input, Select, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  CircleCheck,
  CircleSlash,
  Coffee,
  FileText,
  Gamepad2,
  KeyRound,
  ListRestart,
  Lock,
  Monitor,
  MonitorPlay,
  Power,
  Radio,
  Server,
  Trash2,
} from "lucide-react";
import { useState } from "react";
import { QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { api } from "../../lib/ipc";
import { keys, useUpdateSettings } from "../../lib/queries";
import { ErrorLine, Reveal, Swap } from "./motion";

/** Moonlight sees Patina's installed games through Sunshine on this PC. */
function SunshineSettings() {
  const { t } = useI18n();
  const client = useQueryClient();
  const status = useQuery({ queryKey: keys.sunshine, queryFn: api.getSunshineStatus });
  const applied = (next: Awaited<ReturnType<typeof api.getSunshineStatus>>) =>
    client.setQueryData(keys.sunshine, next);
  const register = useMutation({ mutationFn: api.registerSunshineGames, onSuccess: applied });
  const unregister = useMutation({ mutationFn: api.unregisterSunshineGames, onSuccess: applied });
  const error = register.error ?? unregister.error;

  return (
    <section aria-labelledby="sunshine-heading" className="flex max-w-xl flex-col gap-3">
      <h3 id="sunshine-heading" className="font-semibold text-fg">
        {t("sunshine-heading")}
      </h3>
      <p className="text-fg-muted text-sm">{t("sunshine-description")}</p>
      {status.isPending && <Skeleton className="h-10" />}
      {status.isLoadingError && (
        <QueryError error={status.error} onRetry={() => void status.refetch()} />
      )}
      {status.data && !status.data.is_found && (
        <Badge tone="neutral" icon={CircleSlash} className="fade-in">
          {t("sunshine-not-found")}
        </Badge>
      )}
      {status.data?.is_found && (
        <>
          <Swap
            id={String(status.data.registered)}
            as="div"
            arrival="fade-in"
            className="flex flex-col"
          >
            <Badge tone={status.data.registered > 0 ? "success" : "neutral"} icon={CircleCheck}>
              {t("sunshine-registered", { count: status.data.registered })}
            </Badge>
          </Swap>
          <div className="flex flex-wrap gap-2">
            <Button
              icon={MonitorPlay}
              isLoading={register.isPending}
              onClick={() => register.mutate()}
            >
              {t("sunshine-register")}
            </Button>
            {status.data.registered > 0 && (
              <Button
                variant="ghost"
                className="fade-in"
                icon={Trash2}
                isLoading={unregister.isPending}
                onClick={() => unregister.mutate()}
              >
                {t("sunshine-unregister")}
              </Button>
            )}
          </div>
          <p className="text-fg-subtle text-sm">{t("sunshine-restart-hint")}</p>
        </>
      )}
      <ErrorLine error={error} />
    </section>
  );
}

/** Wake another of the person's PCs before streaming from it. */
function WakeSettings() {
  const { t } = useI18n();
  const devices = useQuery({ queryKey: keys.myDevices, queryFn: api.listMyDevices, retry: false });
  const wake = useMutation({ mutationFn: (keyId: number) => api.wakeDevice(keyId) });
  const others = devices.data?.filter((device) => !device.is_this_device) ?? [];

  return (
    <section aria-labelledby="wake-heading" className="flex max-w-xl flex-col gap-3">
      <h3 id="wake-heading" className="font-semibold text-fg">
        {t("wake-heading")}
      </h3>
      <p className="text-fg-muted text-sm">{t("wake-description")}</p>
      {devices.isPending && <Skeleton className="h-16" />}
      {devices.isLoadingError && (
        <QueryError error={devices.error} onRetry={() => void devices.refetch()} />
      )}
      {devices.data && others.length === 0 && <EmptyState icon={Monitor} title={t("wake-empty")} />}
      {others.length > 0 && (
        <ul className="fade-in flex flex-col divide-y divide-border rounded-md border border-border">
          {others.map((device) => (
            <li key={device.key_id} className="flex items-center gap-3 p-3">
              <Monitor aria-hidden size={16} className="shrink-0 text-fg-muted" />
              <span className="min-w-0 flex-1 truncate text-fg">{device.name}</span>
              {device.can_wake ? (
                <Button
                  variant="secondary"
                  size="sm"
                  icon={Power}
                  isLoading={wake.isPending && wake.variables === device.key_id}
                  onClick={() => wake.mutate(device.key_id)}
                >
                  {t("wake-action")}
                </Button>
              ) : (
                <span className="text-fg-subtle text-sm">{t("wake-unavailable")}</span>
              )}
            </li>
          ))}
        </ul>
      )}
      <Reveal when={wake.isSuccess}>
        <p role="status" className="text-fg-muted text-sm">
          {t("wake-sent")}
        </p>
      </Reveal>
      <ErrorLine error={wake.error} />
    </section>
  );
}

/** OBS scenes follow games, and an overlay text file names the game. */
function ObsSettings({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const update = useUpdateSettings();
  const change = (patch: Partial<Settings>) => update.mutate({ ...settings, ...patch });
  const [address, setAddress] = useState(settings.obs_url);
  const [password, setPassword] = useState("");
  const secrets = useQuery({ queryKey: keys.secrets, queryFn: api.getSecretStatus });
  const scenes = useQuery({
    queryKey: keys.obsScenes,
    queryFn: api.getObsScenes,
    enabled: false,
    retry: false,
  });
  const nowPlaying = useQuery({ queryKey: keys.nowPlayingPath, queryFn: api.getNowPlayingPath });
  const savePassword = useMutation({
    mutationFn: () => api.setSecret("obs_password", password),
    onSuccess: (status) => {
      setPassword("");
      client.setQueryData(keys.secrets, status);
    },
  });
  const removePassword = useMutation({
    mutationFn: () => api.removeSecret("obs_password"),
    onSuccess: (status) => client.setQueryData(keys.secrets, status),
  });
  const sceneOptions = [
    { value: "", label: t("obs-scene-none") },
    ...(scenes.data ?? []).map((scene) => ({ value: scene, label: scene })),
  ];
  const keepScene = (scene: string) =>
    scene && !scenes.data?.includes(scene) ? [{ value: scene, label: scene }] : [];
  const error = update.error ?? savePassword.error ?? removePassword.error;

  return (
    <section aria-labelledby="obs-heading" className="flex max-w-xl flex-col gap-4">
      <h3 id="obs-heading" className="font-semibold text-fg">
        {t("obs-heading")}
      </h3>
      <p className="text-fg-muted text-sm">{t("obs-description")}</p>
      <Switch
        icon={Radio}
        label={t("obs-enabled")}
        checked={settings.obs_enabled}
        onChange={(checked) => change({ obs_enabled: checked })}
      />
      <form
        className="flex items-end gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          change({ obs_url: address.trim() });
        }}
      >
        <Field
          icon={Server}
          label={t("obs-address")}
          description={t("obs-address-hint")}
          className="flex-1"
        >
          {(id) => (
            <Input
              id={id}
              value={address}
              spellCheck={false}
              onChange={(event) => setAddress(event.target.value)}
            />
          )}
        </Field>
        <Button type="submit" variant="secondary" disabled={address.trim() === settings.obs_url}>
          {t("action-save")}
        </Button>
      </form>
      <Swap
        id={secrets.data?.has_obs_password ? "saved" : "none"}
        as="div"
        arrival="fade-in"
        className="block"
      >
        {secrets.data?.has_obs_password ? (
          <div className="flex items-center gap-3">
            <Badge tone="success" icon={KeyRound}>
              {t("obs-password-saved")}
            </Badge>
            <Button
              variant="ghost"
              size="sm"
              icon={Trash2}
              isLoading={removePassword.isPending}
              onClick={() => removePassword.mutate()}
            >
              {t("obs-password-remove")}
            </Button>
          </div>
        ) : (
          <form
            className="flex items-end gap-2"
            onSubmit={(event) => {
              event.preventDefault();
              savePassword.mutate();
            }}
          >
            <Field
              icon={Lock}
              label={t("obs-password")}
              description={t("obs-password-hint")}
              className="flex-1"
            >
              {(id) => (
                <Input
                  id={id}
                  type="password"
                  autoComplete="off"
                  spellCheck={false}
                  value={password}
                  onChange={(event) => setPassword(event.target.value)}
                />
              )}
            </Field>
            <Button
              type="submit"
              variant="secondary"
              isLoading={savePassword.isPending}
              disabled={!password.trim()}
            >
              {t("action-save")}
            </Button>
          </form>
        )}
      </Swap>
      <div className="flex items-center gap-3">
        <Button
          variant="secondary"
          icon={ListRestart}
          isLoading={scenes.isFetching}
          onClick={() => void scenes.refetch()}
        >
          {t("obs-load-scenes")}
        </Button>
        {scenes.data !== undefined && (
          <span role="status" className="reveal-in text-fg-muted text-sm">
            {t("obs-connected", { count: scenes.data.length })}
          </span>
        )}
      </div>
      <ErrorLine error={scenes.error} />
      <div className="grid gap-3 sm:grid-cols-2">
        <Field icon={Gamepad2} label={t("obs-game-scene")}>
          {(id) => (
            <Select
              id={id}
              value={settings.obs_game_scene}
              onChange={(value) => change({ obs_game_scene: value })}
              options={[...sceneOptions, ...keepScene(settings.obs_game_scene)]}
            />
          )}
        </Field>
        <Field icon={Coffee} label={t("obs-idle-scene")}>
          {(id) => (
            <Select
              id={id}
              value={settings.obs_idle_scene}
              onChange={(value) => change({ obs_idle_scene: value })}
              options={[...sceneOptions, ...keepScene(settings.obs_idle_scene)]}
            />
          )}
        </Field>
      </div>
      <Switch
        icon={FileText}
        label={t("now-playing-file")}
        description={t("now-playing-file-hint")}
        checked={settings.now_playing_file}
        onChange={(checked) => change({ now_playing_file: checked })}
      />
      <Reveal when={settings.now_playing_file && Boolean(nowPlaying.data)}>
        <p className="break-all font-mono text-fg-muted text-sm">{nowPlaying.data}</p>
      </Reveal>
      <ErrorLine error={error} />
    </section>
  );
}

export function StreamingSettings({ settings }: { settings: Settings }) {
  return (
    <div className="flex flex-col gap-10">
      <SunshineSettings />
      <WakeSettings />
      <ObsSettings settings={settings} />
    </div>
  );
}
