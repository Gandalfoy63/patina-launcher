import type { LibraryFolder } from "@patina/bindings/LibraryFolder";
import type { Settings as SettingsValue } from "@patina/bindings/Settings";
import {
  Badge,
  Button,
  cx,
  EmptyState,
  Field,
  Logo,
  Progress,
  Select,
  SelectionMark,
  Skeleton,
  Switch,
} from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  CircleAlert,
  CircleCheck,
  Download,
  ExternalLink,
  FolderPlus,
  FolderTree,
  Languages,
  Layers,
  PanelBottomClose,
  Power,
  Save,
  ScanSearch,
  Timer,
  Trash2,
  Wine,
} from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Link, useSearchParams } from "react-router";
import studioLogo from "../assets/gandasdev.svg";
import { BrandMark, RUNNER_MARKS } from "../components/BrandIcon";
import { describeError, QueryError } from "../components/ErrorMessage";
import { InstallFromDrive } from "../components/InstallFromDrive";
import { MoveSuggestions } from "../components/MoveSuggestions";
import { PlatformFoldersDialog } from "../components/PlatformFolders";
import { ReorganizeRoms } from "../components/ReorganizeRoms";
import { useI18n } from "../i18n/I18nProvider";
import { useEntranceOnce } from "../lib/entrances";
import { formatBytes } from "../lib/format";
import { api } from "../lib/ipc";
import { keys, useBootstrap, useUpdateSettings } from "../lib/queries";
import {
  AboutIcon,
  AppearanceIcon,
  BackupIcon,
  BigPictureIcon,
  ClipsIcon,
  CompatibilityIcon,
  DepotIcon,
  DeveloperIcon,
  EmulatorsIcon,
  GeneralIcon,
  MetadataIcon,
  type NavIcon,
  PluginsIcon,
  PrivacyIcon,
  ProfilesIcon,
  StorageIcon,
  StreamingIcon,
} from "../shell/navIcons";
import { Appearance } from "./settings/Appearance";
import { AppUpdates, PackagedUpdates } from "./settings/AppUpdates";
import { Backup } from "./settings/Backup";
import { BigPictureSettings } from "./settings/BigPicture";
import { ClipsSettings } from "./settings/Clips";
import { DatFiles } from "./settings/DatFiles";
import { Depot } from "./settings/Depot";
import { Developer } from "./settings/Developer";
import { Emulators } from "./settings/Emulators";
import { Metadata } from "./settings/Metadata";
import { ErrorLine, MotionList, Reveal } from "./settings/motion";
import { PluginsSettings } from "./settings/Plugins";
import { PrivacySettingsSection } from "./settings/Privacy";
import { Profiles } from "./settings/Profiles";
import { StreamingSettings } from "./settings/Streaming";

type Tab =
  | "general"
  | "library"
  | "depot"
  | "emulators"
  | "big-picture"
  | "metadata"
  | "compatibility"
  | "profiles"
  | "privacy"
  | "about"
  | "appearance"
  | "backup"
  | "clips"
  | "streaming"
  | "plugins"
  | "developer";

const SCAN_INTERVALS = [5, 15, 30, 60];
const PROTON_PROGRESS_EVENT = "proton-install-progress";

type Section = { id: Tab; label: string; icon: NavIcon };

/** Settings as a sidebar of sections, each a real link (?tab=) so Back works. */
export function Settings() {
  const { t } = useI18n();
  const bootstrap = useBootstrap();
  const [params] = useSearchParams();
  const isLinux = bootstrap.data?.platform === "linux";
  const isChild =
    bootstrap.data?.profiles.find((profile) => profile.id === bootstrap.data?.active_profile_id)
      ?.is_child ?? false;
  const sections: Section[] = [
    { id: "general", label: t("settings-general"), icon: GeneralIcon },
    { id: "appearance", label: t("settings-appearance"), icon: AppearanceIcon },
    { id: "library", label: t("settings-library"), icon: StorageIcon },
    { id: "depot", label: t("settings-depot"), icon: DepotIcon },
    { id: "emulators", label: t("settings-emulators"), icon: EmulatorsIcon },
    { id: "big-picture", label: t("settings-big-picture"), icon: BigPictureIcon },
    { id: "metadata", label: t("settings-metadata"), icon: MetadataIcon },
    ...(isLinux
      ? [
          {
            id: "compatibility" as const,
            label: t("settings-compatibility"),
            icon: CompatibilityIcon,
          },
        ]
      : []),
    { id: "profiles", label: t("settings-profiles"), icon: ProfilesIcon },
    { id: "privacy", label: t("settings-privacy"), icon: PrivacyIcon },
    { id: "clips", label: t("settings-overlay-clips"), icon: ClipsIcon },
    { id: "streaming", label: t("settings-streaming"), icon: StreamingIcon },
    ...(isChild
      ? []
      : [
          { id: "plugins" as const, label: t("settings-plugins"), icon: PluginsIcon },
          { id: "backup" as const, label: t("settings-backup"), icon: BackupIcon },
        ]),
    { id: "about", label: t("settings-about"), icon: AboutIcon },
    ...(!isChild && bootstrap.data?.settings.developer_options
      ? [{ id: "developer" as const, label: t("settings-developer"), icon: DeveloperIcon }]
      : []),
  ];
  const requested = params.get("tab");
  const selected = sections.find((section) => section.id === requested) ?? sections[0];
  const paneRef = useRef<HTMLElement>(null);
  const selectedId = selected?.id;
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new section opens at its top
  useLayoutEffect(() => {
    // In braces: Chromium returns a promise here, which React would call as a cleanup.
    paneRef.current?.scrollTo({ top: 0, behavior: "instant" });
  }, [selectedId]);
  useEntranceOnce(paneRef, `settings:${selectedId}`, { isInner: true });
  if (!selected) return null;

  return (
    <div className="flex h-full min-h-0">
      <nav
        aria-label={t("settings-title")}
        className="h-full min-h-0 w-64 shrink-0 overflow-y-auto border-border border-r bg-surface/60 px-3 py-6"
      >
        <h1 className="mb-4 px-3 font-semibold text-fg text-lg">{t("settings-title")}</h1>
        <ul data-selection-track className="relative isolate flex flex-col gap-1">
          {sections.map(({ id, label, icon: Icon }) => {
            const isSelected = id === selected.id;
            return (
              <li key={id}>
                <Link
                  to={`?tab=${id}`}
                  replace
                  aria-current={isSelected ? "page" : undefined}
                  className={cx(
                    "relative flex h-10 items-center gap-3 rounded-md px-3 outline-none transition-colors duration-(--duration-fast) ease-standard focus-visible:ring-2 focus-visible:ring-focus",
                    isSelected ? "text-fg" : "text-fg-muted hover:bg-surface-hover hover:text-fg",
                  )}
                >
                  {isSelected && <SelectionMark />}
                  <Icon
                    aria-hidden
                    size={20}
                    weight={isSelected ? "fill" : "regular"}
                    className={cx("shrink-0", isSelected && "text-accent")}
                  />
                  <span className="truncate">{label}</span>
                </Link>
              </li>
            );
          })}
        </ul>
      </nav>
      <section
        ref={paneRef}
        data-nav-region
        data-page="whole"
        aria-labelledby="settings-section-title"
        className="settings-pane min-w-0 flex-1 overflow-y-auto px-10 py-8 will-change-[transform,opacity]"
      >
        {/* One layer for every section, scrolled or not: see Shell. */}
        <div className="will-change-transform">
          <div key={selected.id} className="max-w-2xl">
            <h2
              id="settings-section-title"
              className="mb-6 flex items-center gap-3 font-semibold text-fg text-xl"
            >
              <selected.icon aria-hidden size={24} weight="duotone" className="text-accent" />
              <span>{selected.label}</span>
            </h2>
            {bootstrap.isPending && <Skeleton className="h-64" />}
            {bootstrap.isLoadingError && (
              <QueryError error={bootstrap.error} onRetry={() => void bootstrap.refetch()} />
            )}
            {bootstrap.data && selected.id === "privacy" && (
              <PrivacySettingsSection settings={bootstrap.data.settings} />
            )}
            {bootstrap.data && selected.id === "clips" && (
              <ClipsSettings settings={bootstrap.data.settings} />
            )}
            {bootstrap.data && selected.id === "streaming" && (
              <StreamingSettings settings={bootstrap.data.settings} />
            )}
            {selected.id === "plugins" && <PluginsSettings />}
            {bootstrap.data && selected.id === "big-picture" && (
              <BigPictureSettings settings={bootstrap.data.settings} />
            )}
            {bootstrap.data && selected.id === "general" && (
              <GeneralSettings settings={bootstrap.data.settings} />
            )}
            {selected.id === "backup" && <Backup />}
            {bootstrap.data && selected.id === "appearance" && (
              <Appearance settings={bootstrap.data.settings} />
            )}
            {selected.id === "library" && (
              <div className="flex flex-col gap-10">
                <LibraryFolders />
                <MoveSuggestions />
                <InstallFromDrive />
                <ReorganizeRoms />
                <DatFiles />
              </div>
            )}
            {bootstrap.data && selected.id === "depot" && (
              <Depot
                settings={bootstrap.data.settings}
                isChild={
                  bootstrap.data.profiles.find(
                    (profile) => profile.id === bootstrap.data.active_profile_id,
                  )?.is_child ?? false
                }
              />
            )}
            {bootstrap.data && selected.id === "emulators" && (
              <Emulators settings={bootstrap.data.settings} />
            )}
            {bootstrap.data && selected.id === "metadata" && (
              <Metadata settings={bootstrap.data.settings} />
            )}
            {selected.id === "compatibility" && <Compatibility />}
            {bootstrap.data && selected.id === "profiles" && (
              <Profiles bootstrap={bootstrap.data} />
            )}
            {bootstrap.data && selected.id === "developer" && (
              <Developer bootstrap={bootstrap.data} />
            )}
            {bootstrap.data && selected.id === "about" && (
              <div className="flex flex-col gap-10">
                <About
                  version={bootstrap.data.version}
                  settings={bootstrap.data.settings}
                  canUnlock={!isChild}
                />
                {bootstrap.data.can_self_update && (
                  <AppUpdates settings={bootstrap.data.settings} />
                )}
                {bootstrap.data.is_package_managed && <PackagedUpdates />}
              </div>
            )}
          </div>
        </div>
      </section>
    </div>
  );
}

const STUDIO_URL = "https://gandasdev.duckdns.org";

/** Presses of the logo that unlock the developer options, each soon after the last. */
const UNLOCK_PRESSES = 5;
const UNLOCK_PAUSE_MS = 2000;
/** The first presses only replay the logo's intro. */
const FIRST_HINT = 3;

/** Counts presses of the logo, and turns the developer options on at the last one. */
function useUnlock(settings: SettingsValue, canUnlock: boolean) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  const [presses, setPresses] = useState(0);
  const isUnlocked = settings.developer_options;
  useEffect(() => {
    if (presses === 0) return;
    const timer = window.setTimeout(() => setPresses(0), UNLOCK_PAUSE_MS);
    return () => window.clearTimeout(timer);
  }, [presses]);
  const press = () => {
    if (!canUnlock) return;
    const next = presses + 1;
    setPresses(next);
    if (!isUnlocked && next === UNLOCK_PRESSES)
      update.mutate({ ...settings, developer_options: true });
  };
  const isHinted = presses >= FIRST_HINT && presses < UNLOCK_PRESSES && !isUnlocked;
  const hint = isHinted ? t("developer-unlock-hint", { count: UNLOCK_PRESSES - presses }) : null;
  return { press, hint, isUnlocked: isUnlocked && canUnlock, error: update.error };
}

function About({
  version,
  settings,
  canUnlock,
}: {
  version: string;
  settings: SettingsValue;
  canUnlock: boolean;
}) {
  const { t } = useI18n();
  const unlock = useUnlock(settings, canUnlock);
  return (
    <div className="flex flex-col gap-8">
      <div className="flex items-center gap-6">
        <button
          type="button"
          onClick={unlock.press}
          className="shrink-0 rounded-md outline-none focus-visible:ring-2 focus-visible:ring-focus"
        >
          <Logo variant="mark" size={88} />
        </button>
        <div className="flex flex-col gap-1">
          <p className="font-semibold text-2xl text-fg">Patina</p>
          <p className="text-fg-muted text-lg tabular-nums">
            {t("about-version-number", { version })}
          </p>
          <p className="text-fg-muted">{t("about-licence")}</p>
          <p role="status" className="min-h-6 text-fg-muted">
            {unlock.isUnlocked ? (
              <Link to="?tab=developer" replace className="fade-in text-accent hover:underline">
                {t("developer-open")}
              </Link>
            ) : (
              unlock.hint
            )}
          </p>
        </div>
      </div>
      <ErrorLine error={unlock.error} />
      <section
        aria-labelledby="about-studio"
        className="flex flex-wrap items-center gap-6 rounded-lg border border-border bg-surface p-6"
      >
        <img src={studioLogo} alt="" width={72} height={72} className="size-18 shrink-0" />
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <p className="text-fg-muted text-sm">{t("about-made-by")}</p>
          <h3 id="about-studio" className="font-semibold text-fg text-xl">
            GandasDev Team
          </h3>
          <p className="text-fg-muted">GandasDev Studio</p>
        </div>
        <Button
          variant="secondary"
          icon={ExternalLink}
          onClick={() => void api.openLink(STUDIO_URL)}
        >
          {t("about-visit-studio")}
        </Button>
      </section>
    </div>
  );
}

function GeneralSettings({ settings }: { settings: SettingsValue }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  const change = (patch: Partial<SettingsValue>) => update.mutate({ ...settings, ...patch });

  return (
    <div className="flex flex-col gap-6">
      <Field icon={Languages} label={t("setting-language")}>
        {(id) => (
          <Select
            id={id}
            value={settings.language}
            onChange={(value) => change({ language: value as SettingsValue["language"] })}
            options={[
              { value: "system", label: t("language-system") },
              { value: "en", label: "English" },
              { value: "fr", label: "Français" },
            ]}
          />
        )}
      </Field>
      <Switch
        icon={Power}
        label={t("setting-start-with-os")}
        description={t("setting-start-with-os-help")}
        checked={settings.start_with_os}
        onChange={(checked) => change({ start_with_os: checked })}
      />
      <Switch
        icon={PanelBottomClose}
        label={t("setting-close-to-tray")}
        description={t("setting-close-to-tray-help")}
        checked={settings.close_to_tray}
        onChange={(checked) => change({ close_to_tray: checked })}
      />
      <Switch
        icon={Save}
        label={t("setting-back-up-saves")}
        description={t("setting-back-up-saves-help")}
        checked={settings.back_up_saves}
        onChange={(checked) => change({ back_up_saves: checked })}
      />
      <Switch
        icon={ScanSearch}
        label={t("setting-auto-scan")}
        checked={settings.auto_scan}
        onChange={(checked) => change({ auto_scan: checked })}
      />
      <Reveal when={settings.auto_scan}>
        <Field icon={Timer} label={t("setting-auto-scan-interval")}>
          {(id) => (
            <Select
              id={id}
              value={String(settings.auto_scan_minutes)}
              onChange={(value) => change({ auto_scan_minutes: Number(value) })}
              options={SCAN_INTERVALS.map((minutes) => ({
                value: String(minutes),
                label: t("minutes", { count: minutes }),
              }))}
            />
          )}
        </Field>
      </Reveal>
      <ErrorLine error={update.error} />
    </div>
  );
}

function LibraryFolders() {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const folders = useQuery({ queryKey: keys.folders, queryFn: api.listLibraryFolders });
  const refresh = () => {
    void client.invalidateQueries({ queryKey: keys.folders });
    void client.invalidateQueries({ queryKey: keys.games });
  };
  const add = useMutation({
    mutationFn: async () => {
      const picked = await open({
        directory: true,
        multiple: false,
        title: t("action-add-folder"),
      });
      if (typeof picked !== "string") return;
      await api.addLibraryFolder(picked);
      await api.importLibrary();
    },
    onSuccess: refresh,
  });
  const remove = useMutation({ mutationFn: api.removeLibraryFolder, onSuccess: refresh });
  const [presetFolder, setPresetFolder] = useState<LibraryFolder | null>(null);

  return (
    <div className="flex flex-col gap-4">
      <p className="text-fg-muted">{t("library-folders-description")}</p>
      {folders.isPending && <Skeleton className="h-16" />}
      {folders.isLoadingError && (
        <QueryError error={folders.error} onRetry={() => void folders.refetch()} />
      )}
      {folders.data?.length === 0 && (
        <EmptyState icon={FolderPlus} title={t("library-folders-empty")} />
      )}
      {folders.data && folders.data.length > 0 && (
        <MotionList className="fade-in flex flex-col gap-2">
          {folders.data.map((folder) => (
            <li
              key={folder.id}
              className="flex items-center gap-3 rounded-md border border-border bg-surface p-3"
            >
              <div className="min-w-0 flex-1">
                <p className="truncate font-mono text-fg text-sm">{folder.path}</p>
                <p className="mt-1 text-fg-subtle text-xs tabular-nums">
                  {folder.is_available
                    ? folder.free_bytes !== null &&
                      t("folder-free", { free: formatBytes(locale, folder.free_bytes) })
                    : null}
                </p>
              </div>
              {!folder.is_available && (
                <Badge tone="warning" icon={CircleAlert}>
                  {t("folder-unavailable")}
                </Badge>
              )}
              {folder.is_available && (
                <Button
                  variant="ghost"
                  size="sm"
                  icon={FolderTree}
                  onClick={() => setPresetFolder(folder)}
                >
                  {t("action-platform-folders")}
                </Button>
              )}
              <Button
                variant="ghost"
                size="sm"
                icon={Trash2}
                isLoading={remove.isPending && remove.variables === folder.id}
                onClick={() => remove.mutate(folder.id)}
              >
                {t("action-remove")}
              </Button>
            </li>
          ))}
        </MotionList>
      )}
      <div className="flex items-center gap-3">
        <Button
          variant="secondary"
          icon={FolderPlus}
          isLoading={add.isPending}
          onClick={() => add.mutate()}
        >
          {t("action-add-folder")}
        </Button>
        {(add.isError || remove.isError) && (
          <span role="alert" className="reveal-in text-danger">
            {describeError(t, add.error ?? remove.error)}
          </span>
        )}
      </div>
      <PlatformFoldersDialog folder={presetFolder} onClose={() => setPresetFolder(null)} />
    </div>
  );
}

function Compatibility() {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const runners = useQuery({ queryKey: keys.runners, queryFn: api.listRunners });
  const [progress, setProgress] = useState<{ received: number; total: number | null } | null>(null);
  const install = useMutation({
    mutationFn: api.installProtonGe,
    onSettled: () => {
      setProgress(null);
      void client.invalidateQueries({ queryKey: keys.runners });
    },
  });

  useEffect(() => {
    const unlisten = listen<[number, number | null]>(PROTON_PROGRESS_EVENT, (event) => {
      const [received, total] = event.payload;
      setProgress({ received, total });
    });
    return () => void unlisten.then((stop) => stop());
  }, []);

  return (
    <div className="flex flex-col gap-4">
      <p className="text-fg-muted">{t("runners-description")}</p>
      {runners.isPending && <Skeleton className="h-16" />}
      {runners.isLoadingError && (
        <QueryError error={runners.error} onRetry={() => void runners.refetch()} />
      )}
      {runners.data?.length === 0 && <EmptyState icon={Wine} title={t("runners-empty")} />}
      {runners.data && runners.data.length > 0 && (
        <MotionList className="flex flex-col gap-2">
          {runners.data.map((runner) => (
            <li
              key={runner.path}
              className="flex items-center gap-3 rounded-md border border-border bg-surface p-3"
            >
              {runner.runner.kind === "wine" ? (
                <BrandMark mark={RUNNER_MARKS.wine} size={20} className="text-fg-muted" />
              ) : (
                <Layers aria-hidden size={20} className="text-fg-muted" />
              )}
              <div className="min-w-0">
                <p className="text-fg">
                  {runner.runner.kind === "wine" ? t("runner-wine") : runner.name}
                </p>
                <p className="truncate font-mono text-fg-subtle text-xs">{runner.path}</p>
              </div>
            </li>
          ))}
        </MotionList>
      )}
      <div className="flex flex-col gap-3">
        <Button
          variant="primary"
          icon={Download}
          className="self-start"
          isLoading={install.isPending}
          onClick={() => install.mutate()}
        >
          {t("action-install-proton")}
        </Button>
        <Reveal when={progress !== null}>
          {progress && (
            <Progress
              value={progress.total ? progress.received / progress.total : undefined}
              label={t("proton-downloading", {
                received: formatBytes(locale, progress.received),
                total: progress.total ? formatBytes(locale, progress.total) : "",
              })}
            />
          )}
        </Reveal>
        <Reveal when={install.isSuccess}>
          <p className="flex items-center gap-2 text-fg-muted">
            <CircleCheck aria-hidden size={16} className="land-in text-success" />
            {t("proton-installed", { name: install.data?.name ?? "" })}
          </p>
        </Reveal>
        <ErrorLine error={install.error} />
      </div>
    </div>
  );
}
