import type { DepotSystemFiles } from "@patina/bindings/DepotSystemFiles";
import type { EmulatorStatus } from "@patina/bindings/EmulatorStatus";
import type { InstallProgress } from "@patina/bindings/InstallProgress";
import type { Platform } from "@patina/bindings/Platform";
import type { PlatformEmulators } from "@patina/bindings/PlatformEmulators";
import type { Settings } from "@patina/bindings/Settings";
import type { SystemFileKind } from "@patina/bindings/SystemFileKind";
import {
  Badge,
  Button,
  cx,
  EmptyState,
  Field,
  Progress,
  Select,
  Skeleton,
  Switch,
} from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  CircleAlert,
  CircleCheck,
  CircuitBoard,
  Cpu,
  Download,
  FileUp,
  Gamepad,
  Gamepad2,
  Inbox,
  KeyRound,
  type LucideIcon,
  MemoryStick,
  Send,
  Server,
  ThumbsUp,
  Trash2,
  Wrench,
} from "lucide-react";
import { useEffect, useState } from "react";
import { Link } from "react-router";
import { EmulatorLogo, PlatformIcon } from "../../components/BrandIcon";
import { ComboEditor, isComplete } from "../../components/ControllerCombos";
import { DisplayFilterSettings } from "../../components/DisplayFilters";
import { QueryError } from "../../components/ErrorMessage";
import { useI18n } from "../../i18n/I18nProvider";
import { formatBytes } from "../../lib/format";
import { api } from "../../lib/ipc";
import { platformLabel } from "../../lib/labels";
import {
  keys,
  useBootstrap,
  useDepotRequests,
  useDepotStatus,
  useUpdateSettings,
} from "../../lib/queries";
import { ErrorLine, Reveal, Swap } from "./motion";

const INSTALL_PROGRESS_EVENT = "emulator-install-progress";

/** The file types the picker offers for each system file. */
const SYSTEM_FILE_EXTENSIONS: Record<SystemFileKind, string[]> = {
  switch_keys: ["keys"],
  switch_firmware: ["zip"],
  ps2_bios: ["bin", "rom"],
};

/** Enough to fill the view, so the sections below do not show and then drop away. */
const PLATFORM_SKELETONS = ["first", "second", "third"];

/** One card per platform: which emulator, its install, and its system files. */
export function Emulators({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const emulators = useQuery({ queryKey: keys.emulators, queryFn: api.listEmulators });
  // The Depot is optional: without one, or while it loads, nothing is recommended.
  const depot = useQuery({
    queryKey: keys.depotSystemFiles,
    queryFn: api.depotSystemFiles,
    retry: false,
  });

  return (
    <div className="flex flex-col gap-6">
      <p className="text-fg-muted">{t("emulators-description")}</p>
      {emulators.isPending &&
        PLATFORM_SKELETONS.map((key) => <Skeleton key={key} className="h-48" />)}
      {emulators.isLoadingError && (
        <QueryError error={emulators.error} onRetry={() => void emulators.refetch()} />
      )}
      {emulators.data?.length === 0 && <EmptyState icon={Gamepad2} title={t("emulators-empty")} />}
      {depot.isLoadingError && (
        <p role="alert" className="reveal-in text-fg-subtle text-sm">
          {t("system-files-depot-error")}
        </p>
      )}
      {emulators.data?.map((platform) => (
        <PlatformCard
          key={platform.platform}
          platform={platform}
          settings={settings}
          depot={depot.data}
        />
      ))}
      <GlobalCombos settings={settings} />
      <GamepadDriverSetting settings={settings} />
      <DisplayFilterSettings settings={settings} />
      <NativePortsSetting settings={settings} />
    </div>
  );
}

/** Off by default: installing ports downloads programs from GitHub. */
function NativePortsSetting({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  return (
    <section aria-labelledby="native-ports-heading" className="flex max-w-xl flex-col gap-3">
      <h3 id="native-ports-heading" className="font-semibold text-fg">
        {t("ports-setting-heading")}
      </h3>
      <Switch
        icon={Wrench}
        label={t("ports-setting")}
        description={t("ports-setting-help")}
        checked={settings.native_ports_enabled}
        onChange={(checked) => update.mutate({ ...settings, native_ports_enabled: checked })}
      />
      <ErrorLine error={update.error} />
    </section>
  );
}

/** Windows only: the person chooses a virtual gamepad driver, or none. */
function GamepadDriverSetting({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  if (useBootstrap().data?.platform !== "windows") return null;
  return (
    <section aria-labelledby="gamepad-driver-heading" className="flex max-w-xl flex-col gap-3">
      <h3 id="gamepad-driver-heading" className="font-semibold text-fg">
        {t("gamepad-driver")}
      </h3>
      <Field
        icon={Gamepad}
        label={t("gamepad-driver-label")}
        description={t("gamepad-driver-hint")}
      >
        {(id) => (
          <Select
            id={id}
            value={settings.windows_gamepad_driver}
            onChange={(value) =>
              update.mutate({
                ...settings,
                windows_gamepad_driver: value as Settings["windows_gamepad_driver"],
              })
            }
            options={[
              { value: "none", label: t("gamepad-driver-none") },
              { value: "vigem_bus", label: t("gamepad-driver-vigem") },
            ]}
          />
        )}
      </Field>
      <ErrorLine error={update.error} />
    </section>
  );
}

function GlobalCombos({ settings }: { settings: Settings }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  const [draft, setDraft] = useState(settings.controller_combos);
  return (
    <section aria-labelledby="combos-heading" className="flex max-w-xl flex-col gap-4">
      <div>
        <h3 id="combos-heading" className="font-semibold text-fg">
          {t("combo-title")}
        </h3>
        <p className="text-fg-muted text-sm">{t("combo-description")}</p>
      </div>
      <ComboEditor
        combos={draft}
        onChange={(next) => {
          setDraft(next);
          if (isComplete(next)) update.mutate({ ...settings, controller_combos: next });
        }}
      />
      <ErrorLine error={update.error} />
    </section>
  );
}

function PlatformCard({
  platform,
  settings,
  depot,
}: {
  platform: PlatformEmulators;
  settings: Settings;
  depot: DepotSystemFiles | undefined;
}) {
  const { t } = useI18n();
  const recommendedId = depot?.recommended.find(
    (recommendation) => recommendation.platform === platform.platform,
  )?.emulator_id;
  const update = useUpdateSettings();
  const client = useQueryClient();
  const selected = platform.emulators.find((emulator) => emulator.id === platform.selected_id);
  const choose = (emulatorId: string) =>
    update.mutate(
      { ...settings, emulators: { ...settings.emulators, [platform.platform]: emulatorId } },
      { onSuccess: () => void client.invalidateQueries({ queryKey: keys.emulators }) },
    );

  return (
    <section className="flex flex-col gap-4 rounded-lg border border-border bg-surface p-4">
      <h3 className="flex items-center gap-3 font-semibold text-fg">
        <PlatformIcon platform={platform.platform} size={20} className="text-fg-muted" />
        {platformLabel(t, platform.platform)}
      </h3>
      <Field icon={Cpu} label={t("emulator-label")}>
        {(id) => (
          <Select
            id={id}
            value={platform.selected_id}
            onChange={choose}
            options={platform.emulators.map((emulator) => ({
              value: emulator.id,
              icon: <EmulatorLogo emulatorId={emulator.id} size={16} />,
              label: !emulator.is_installable
                ? t("emulator-name-unavailable", { name: emulator.name })
                : emulator.id === recommendedId
                  ? t("emulator-name-recommended", { name: emulator.name })
                  : emulator.name,
            }))}
          />
        )}
      </Field>
      <ErrorLine error={update.error} />
      {selected && (
        <EmulatorDetails
          platform={platform.platform}
          emulator={selected}
          isRecommended={selected.id === recommendedId}
          depotKinds={depot?.kinds ?? []}
        />
      )}
    </section>
  );
}

function EmulatorDetails({
  platform,
  emulator,
  isRecommended,
  depotKinds,
}: {
  platform: Platform;
  emulator: EmulatorStatus;
  isRecommended: boolean;
  depotKinds: SystemFileKind[];
}) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const [progress, setProgress] = useState<InstallProgress | null>(null);
  const [seatedId, setSeatedId] = useState<string | null>(null);
  // The logo seats once: choosing another emulator and coming back is not news.
  const [shownId, setShownId] = useState(emulator.id);
  if (shownId !== emulator.id) {
    setShownId(emulator.id);
    setSeatedId(null);
  }
  const refresh = () => void client.invalidateQueries({ queryKey: keys.emulators });
  const install = useMutation({
    mutationFn: () => api.installEmulator(emulator.id),
    onSettled: () => {
      setProgress(null);
      refresh();
    },
  });
  const uninstall = useMutation({
    mutationFn: () => api.uninstallEmulator(emulator.id),
    onSettled: refresh,
  });

  useEffect(() => {
    const unlisten = listen<InstallProgress>(INSTALL_PROGRESS_EVENT, (event) => {
      if (event.payload.emulator_id === emulator.id) setProgress(event.payload);
    });
    return () => void unlisten.then((stop) => stop());
  }, [emulator.id]);

  const isManaged = emulator.installed_version !== null;
  const usesSystemCopy = !isManaged && emulator.system_program !== null;
  const error = install.error ?? uninstall.error;
  // Waits for the installed state, so the logo drops in together with its badge.
  const isSeating = isManaged && seatedId === emulator.id;

  return (
    <div className="flex flex-col gap-4">
      <div className={cx("flex flex-wrap items-center gap-3", isSeating && "settings-knock")}>
        <Swap
          id={emulator.id}
          arrival="fade-in"
          className="flex items-center gap-2 font-semibold text-fg"
        >
          <EmulatorLogo
            emulatorId={emulator.id}
            size={28}
            className={cx("shrink-0 rounded-sm", isSeating && "settings-seat")}
          />
          {emulator.name}
        </Swap>
        <Swap id={`${emulator.id} ${installStateOf(emulator)}`} className="inline-flex min-w-0">
          <InstallState emulator={emulator} />
        </Swap>
        {isRecommended && (
          <span className="fade-in" title={t("emulator-recommended-help")}>
            <Badge tone="info" icon={ThumbsUp}>
              {t("emulator-recommended")}
            </Badge>
          </span>
        )}
        <div className="ml-auto flex gap-2">
          {emulator.is_installable && (
            <Button
              variant={isManaged ? "secondary" : "primary"}
              size="sm"
              icon={Download}
              isLoading={install.isPending}
              onClick={() => {
                setSeatedId(null);
                install.mutate(undefined, { onSuccess: () => setSeatedId(emulator.id) });
              }}
            >
              {isManaged ? t("action-update") : t("action-install")}
            </Button>
          )}
          {isManaged && (
            <Button
              variant="ghost"
              size="sm"
              className="fade-in"
              icon={Trash2}
              isLoading={uninstall.isPending}
              disabled={install.isPending}
              onClick={() => uninstall.mutate()}
            >
              {t("action-uninstall")}
            </Button>
          )}
        </div>
      </div>
      <Reveal when={progress !== null}>
        {progress && (
          <Progress
            value={progress.total ? progress.received / progress.total : undefined}
            label={t("emulator-downloading", {
              received: formatBytes(locale, progress.received),
              total: progress.total ? formatBytes(locale, progress.total) : "",
            })}
          />
        )}
      </Reveal>
      <ErrorLine error={error} />
      {emulator.system_files.length > 0 &&
        (usesSystemCopy ? (
          <p className="fade-in text-fg-subtle text-sm">{t("system-files-own-copy")}</p>
        ) : (
          <SystemFiles platform={platform} emulator={emulator} depotKinds={depotKinds} />
        ))}
    </div>
  );
}

function installStateOf(emulator: EmulatorStatus): string {
  if (emulator.installed_version) return "installed";
  if (emulator.system_program) return "system";
  return emulator.is_installable ? "missing" : "unavailable";
}

function InstallState({ emulator }: { emulator: EmulatorStatus }) {
  const { t } = useI18n();
  if (emulator.installed_version) {
    return (
      <Badge tone="success" icon={CircleCheck}>
        {t("emulator-installed", { version: emulator.installed_version })}
      </Badge>
    );
  }
  if (emulator.system_program) {
    return (
      <div className="flex min-w-0 flex-col gap-1">
        <Badge tone="info" icon={CircleCheck}>
          {t("emulator-system-copy")}
        </Badge>
        <span className="truncate font-mono text-fg-subtle text-xs">{emulator.system_program}</span>
      </div>
    );
  }
  if (!emulator.is_installable) {
    return (
      <Badge tone="warning" icon={CircleAlert}>
        {t("emulator-unavailable")}
      </Badge>
    );
  }
  return <Badge icon={CircleAlert}>{t("emulator-not-installed")}</Badge>;
}

const SYSTEM_FILE_ICONS: Record<SystemFileKind, LucideIcon> = {
  switch_keys: KeyRound,
  switch_firmware: CircuitBoard,
  ps2_bios: MemoryStick,
};

function SystemFileIcon({ kind }: { kind: SystemFileKind }) {
  const Icon = SYSTEM_FILE_ICONS[kind];
  return <Icon aria-hidden size={18} className="shrink-0 text-fg-muted" />;
}

function SystemFiles({
  platform,
  emulator,
  depotKinds,
}: {
  platform: Platform;
  emulator: EmulatorStatus;
  depotKinds: SystemFileKind[];
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const depot = useDepotStatus();
  const isLinked = depot.data?.is_linked === true;
  const requests = useDepotRequests(isLinked);
  const ask = useMutation({
    mutationFn: (kind: SystemFileKind) =>
      api.createDepotRequest({
        kind: "system_file",
        title: "",
        platform,
        catalog_key: null,
        system_kind: kind,
        note: null,
      }),
    onSettled: () => void client.invalidateQueries({ queryKey: keys.depotRequests }),
  });
  const isRequested = (kind: SystemFileKind) =>
    requests.data?.some(
      (request) =>
        request.system_kind === kind &&
        request.status !== "declined" &&
        request.status !== "cancelled",
    ) === true;
  const fromDepot = useMutation({
    mutationFn: (kind: SystemFileKind) => api.installSystemFileFromDepot(emulator.id, kind),
    onSettled: () => void client.invalidateQueries({ queryKey: keys.emulators }),
  });
  const importFile = useMutation({
    mutationFn: async (kind: SystemFileKind) => {
      const picked = await open({
        multiple: false,
        title: t(`system-file-${kind}`),
        filters: [{ name: t(`system-file-${kind}`), extensions: SYSTEM_FILE_EXTENSIONS[kind] }],
      });
      if (typeof picked !== "string") return;
      await api.importSystemFile(emulator.id, kind, picked);
    },
    onSettled: () => void client.invalidateQueries({ queryKey: keys.emulators }),
  });
  const error = importFile.error ?? fromDepot.error ?? ask.error;

  return (
    <div className="fade-in flex flex-col gap-2">
      <h4 className="font-semibold text-fg text-sm">{t("system-files-title")}</h4>
      <p className="text-fg-subtle text-sm">{t("system-files-help")}</p>
      <ul className="flex flex-col gap-2">
        {emulator.system_files.map((file) => (
          <li
            key={file.kind}
            className="flex items-center gap-3 rounded-md border border-border bg-surface-raised p-3"
          >
            <SystemFileIcon kind={file.kind} />
            <span className="flex-1 text-fg">{t(`system-file-${file.kind}`)}</span>
            <Swap id={file.is_present ? "present" : "missing"}>
              {file.is_present ? (
                <Badge tone="success" icon={CircleCheck}>
                  {t("system-file-present")}
                </Badge>
              ) : (
                <Badge tone="warning" icon={CircleAlert}>
                  {t("system-file-missing")}
                </Badge>
              )}
            </Swap>
            {depotKinds.includes(file.kind) && (
              <Button
                variant="secondary"
                size="sm"
                className="fade-in"
                icon={Server}
                isLoading={fromDepot.isPending && fromDepot.variables === file.kind}
                disabled={importFile.isPending}
                onClick={() => fromDepot.mutate(file.kind)}
              >
                {t("action-get-from-depot")}
              </Button>
            )}
            {/* Missing here and on the Depot: ask its owner. */}
            {isLinked &&
              !file.is_present &&
              !depotKinds.includes(file.kind) &&
              (isRequested(file.kind) ? (
                <Link
                  to="/requests"
                  className="fade-in inline-flex h-8 items-center gap-2 rounded-md px-3 text-accent text-sm outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
                >
                  <Inbox aria-hidden size={16} />
                  {t("system-file-requested")}
                </Link>
              ) : (
                <Button
                  variant="ghost"
                  size="sm"
                  icon={Send}
                  isLoading={ask.isPending && ask.variables === file.kind}
                  onClick={() => ask.mutate(file.kind)}
                >
                  {t("action-request-from-depot")}
                </Button>
              ))}
            <Button
              variant="secondary"
              size="sm"
              icon={FileUp}
              isLoading={importFile.isPending && importFile.variables === file.kind}
              disabled={fromDepot.isPending}
              onClick={() => importFile.mutate(file.kind)}
            >
              {file.is_present ? t("action-replace") : t("action-import")}
            </Button>
          </li>
        ))}
      </ul>
      <ErrorLine error={error} />
    </div>
  );
}
