import type { Bootstrap } from "@patina/bindings/Bootstrap";
import type { Settings as SettingsValue } from "@patina/bindings/Settings";
import {
  Badge,
  Button,
  cx,
  Dialog,
  EmptyState,
  Field,
  Input,
  Logo,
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
  Download,
  FolderPlus,
  Gamepad2,
  HardDrive,
  Images,
  Info,
  Layers,
  type LucideIcon,
  SlidersHorizontal,
  Trash2,
  UserPlus,
  Users,
  Wine,
} from "lucide-react";
import { useEffect, useState } from "react";
import { Link, useSearchParams } from "react-router";
import { BrandMark, RUNNER_MARKS } from "../components/BrandIcon";
import { describeError, QueryError } from "../components/ErrorMessage";
import { ReorganizeRoms } from "../components/ReorganizeRoms";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes } from "../lib/format";
import { api } from "../lib/ipc";
import { keys, useBootstrap, useUpdateSettings } from "../lib/queries";
import { DatFiles } from "./settings/DatFiles";
import { Emulators } from "./settings/Emulators";
import { Metadata } from "./settings/Metadata";

type Tab =
  "general" | "library" | "emulators" | "metadata" | "compatibility" | "profiles" | "about";

const SCAN_INTERVALS = [5, 15, 30, 60];
const PROTON_PROGRESS_EVENT = "proton-install-progress";

type Section = { id: Tab; label: string; icon: LucideIcon };

/** Settings as a sidebar of sections, each a real link (?tab=) so Back works. */
export function Settings() {
  const { t } = useI18n();
  const bootstrap = useBootstrap();
  const [params] = useSearchParams();
  const isLinux = bootstrap.data?.platform === "linux";
  const sections: Section[] = [
    { id: "general", label: t("settings-general"), icon: SlidersHorizontal },
    { id: "library", label: t("settings-library"), icon: HardDrive },
    { id: "emulators", label: t("settings-emulators"), icon: Gamepad2 },
    { id: "metadata", label: t("settings-metadata"), icon: Images },
    ...(isLinux
      ? [{ id: "compatibility" as const, label: t("settings-compatibility"), icon: Layers }]
      : []),
    { id: "profiles", label: t("settings-profiles"), icon: Users },
    { id: "about", label: t("settings-about"), icon: Info },
  ];
  const requested = params.get("tab");
  const selected = sections.find((section) => section.id === requested) ?? sections[0];
  if (!selected) return null;

  return (
    <div className="flex h-full min-h-0">
      <nav
        aria-label={t("settings-title")}
        className="w-64 shrink-0 border-border border-r bg-surface/60 px-3 py-6"
      >
        <h1 className="mb-4 px-3 font-semibold text-fg text-lg">{t("settings-title")}</h1>
        <ul className="flex flex-col gap-1">
          {sections.map(({ id, label, icon: Icon }) => {
            const isSelected = id === selected.id;
            return (
              <li key={id}>
                <Link
                  to={`?tab=${id}`}
                  replace
                  aria-current={isSelected ? "page" : undefined}
                  className={cx(
                    "flex h-10 items-center gap-3 rounded-md px-3 outline-none focus-visible:ring-2 focus-visible:ring-focus",
                    isSelected
                      ? "bg-surface-raised text-fg"
                      : "text-fg-muted hover:bg-surface-hover hover:text-fg",
                  )}
                >
                  <Icon aria-hidden size={18} className={isSelected ? "text-accent" : undefined} />
                  <span className="truncate">{label}</span>
                </Link>
              </li>
            );
          })}
        </ul>
      </nav>
      <section
        aria-labelledby="settings-section-title"
        className="min-w-0 flex-1 overflow-y-auto px-10 py-8"
      >
        <div className="max-w-2xl">
          <h2
            id="settings-section-title"
            className="mb-6 flex items-center gap-3 font-semibold text-fg text-xl"
          >
            <selected.icon aria-hidden size={22} className="text-fg-subtle" />
            {selected.label}
          </h2>
          {bootstrap.isPending && <Skeleton className="h-64" />}
          {bootstrap.isError && (
            <QueryError error={bootstrap.error} onRetry={() => void bootstrap.refetch()} />
          )}
          {bootstrap.data && selected.id === "general" && (
            <GeneralSettings settings={bootstrap.data.settings} />
          )}
          {selected.id === "library" && (
            <div className="flex flex-col gap-10">
              <LibraryFolders />
              <ReorganizeRoms />
              <DatFiles />
            </div>
          )}
          {bootstrap.data && selected.id === "emulators" && (
            <Emulators settings={bootstrap.data.settings} />
          )}
          {bootstrap.data && selected.id === "metadata" && (
            <Metadata settings={bootstrap.data.settings} />
          )}
          {selected.id === "compatibility" && <Compatibility />}
          {bootstrap.data && selected.id === "profiles" && <Profiles bootstrap={bootstrap.data} />}
          {bootstrap.data && selected.id === "about" && <About version={bootstrap.data.version} />}
        </div>
      </section>
    </div>
  );
}

function About({ version }: { version: string }) {
  const { t } = useI18n();
  return (
    <div className="flex items-start gap-4">
      <Logo variant="mark" size={40} />
      <div className="flex flex-col gap-1 text-fg-muted">
        <p className="font-semibold text-fg">{t("about-version", { version })}</p>
        <p>{t("about-licence")}</p>
      </div>
    </div>
  );
}

function GeneralSettings({ settings }: { settings: SettingsValue }) {
  const { t } = useI18n();
  const update = useUpdateSettings();
  const change = (patch: Partial<SettingsValue>) => update.mutate({ ...settings, ...patch });

  return (
    <div className="flex flex-col gap-6">
      <Field label={t("setting-language")}>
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
      <Field label={t("setting-grid-density")}>
        {(id) => (
          <Select
            id={id}
            value={settings.grid_density}
            onChange={(value) => change({ grid_density: value as SettingsValue["grid_density"] })}
            options={[
              { value: "comfortable", label: t("density-comfortable") },
              { value: "compact", label: t("density-compact") },
            ]}
          />
        )}
      </Field>
      <Switch
        label={t("setting-start-with-os")}
        description={t("setting-start-with-os-help")}
        checked={settings.start_with_os}
        onChange={(checked) => change({ start_with_os: checked })}
      />
      <Switch
        label={t("setting-close-to-tray")}
        description={t("setting-close-to-tray-help")}
        checked={settings.close_to_tray}
        onChange={(checked) => change({ close_to_tray: checked })}
      />
      <Switch
        label={t("setting-auto-scan")}
        checked={settings.auto_scan}
        onChange={(checked) => change({ auto_scan: checked })}
      />
      {settings.auto_scan && (
        <Field label={t("setting-auto-scan-interval")}>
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
      )}
      {update.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, update.error)}
        </p>
      )}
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

  return (
    <div className="flex flex-col gap-4">
      <p className="text-fg-muted">{t("library-folders-description")}</p>
      {folders.isPending && <Skeleton className="h-16" />}
      {folders.isError && (
        <QueryError error={folders.error} onRetry={() => void folders.refetch()} />
      )}
      {folders.data?.length === 0 && (
        <EmptyState icon={FolderPlus} title={t("library-folders-empty")} />
      )}
      {folders.data && folders.data.length > 0 && (
        <ul className="flex flex-col gap-2">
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
        </ul>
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
          <span role="alert" className="text-danger">
            {describeError(t, add.error ?? remove.error)}
          </span>
        )}
      </div>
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
      {runners.isError && (
        <QueryError error={runners.error} onRetry={() => void runners.refetch()} />
      )}
      {runners.data?.length === 0 && <EmptyState icon={Wine} title={t("runners-empty")} />}
      {runners.data && runners.data.length > 0 && (
        <ul className="flex flex-col gap-2">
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
        </ul>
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
        {progress && (
          <Progress
            value={progress.total ? progress.received / progress.total : undefined}
            label={t("proton-downloading", {
              received: formatBytes(locale, progress.received),
              total: progress.total ? formatBytes(locale, progress.total) : "",
            })}
          />
        )}
        {install.isSuccess && (
          <p className="text-fg-muted">{t("proton-installed", { name: install.data.name })}</p>
        )}
        {install.isError && (
          <p role="alert" className="text-danger">
            {describeError(t, install.error)}
          </p>
        )}
      </div>
    </div>
  );
}

function Profiles({ bootstrap }: { bootstrap: Bootstrap }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [isCreating, setIsCreating] = useState(false);
  const [name, setName] = useState("");
  const [pendingDelete, setPendingDelete] = useState<{ id: string; name: string } | null>(null);
  const refresh = () => client.invalidateQueries();
  const create = useMutation({
    mutationFn: api.createProfile,
    onSuccess: () => {
      setIsCreating(false);
      setName("");
      void refresh();
    },
  });
  const switchTo = useMutation({ mutationFn: api.switchProfile, onSuccess: () => void refresh() });
  const remove = useMutation({
    mutationFn: api.deleteProfile,
    onSuccess: () => {
      setPendingDelete(null);
      void refresh();
    },
  });
  const error = create.error ?? switchTo.error ?? remove.error;

  return (
    <div className="flex flex-col gap-4">
      <ul className="flex flex-col gap-2">
        {bootstrap.profiles.map((profile) => {
          const isActive = profile.id === bootstrap.active_profile_id;
          return (
            <li
              key={profile.id}
              className="flex items-center gap-3 rounded-md border border-border bg-surface p-3"
            >
              <span className="flex-1 truncate text-fg">{profile.name}</span>
              {isActive ? (
                <Badge tone="accent">{t("profile-active")}</Badge>
              ) : (
                <>
                  <Button
                    variant="secondary"
                    size="sm"
                    isLoading={switchTo.isPending && switchTo.variables === profile.id}
                    onClick={() => switchTo.mutate(profile.id)}
                  >
                    {t("action-switch")}
                  </Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    icon={Trash2}
                    onClick={() => setPendingDelete({ id: profile.id, name: profile.name })}
                  >
                    {t("action-delete")}
                  </Button>
                </>
              )}
            </li>
          );
        })}
      </ul>
      <Button
        variant="secondary"
        icon={UserPlus}
        className="self-start"
        onClick={() => setIsCreating(true)}
      >
        {t("action-add-profile")}
      </Button>
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}

      <Dialog
        isOpen={isCreating}
        title={t("action-add-profile")}
        closeLabel={t("action-cancel")}
        onClose={() => setIsCreating(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setIsCreating(false)}>
              {t("action-cancel")}
            </Button>
            <Button
              isLoading={create.isPending}
              disabled={name.trim().length === 0}
              onClick={() => create.mutate(name)}
            >
              {t("action-create")}
            </Button>
          </>
        }
      >
        <Field label={t("profile-name")}>
          {(id) => (
            <Input
              id={id}
              value={name}
              maxLength={40}
              autoFocus
              onChange={(event) => setName(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter" && name.trim()) create.mutate(name);
              }}
            />
          )}
        </Field>
      </Dialog>

      <Dialog
        isOpen={pendingDelete !== null}
        title={t("profile-delete-title")}
        closeLabel={t("action-cancel")}
        onClose={() => setPendingDelete(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setPendingDelete(null)}>
              {t("action-cancel")}
            </Button>
            <Button
              variant="danger"
              icon={Trash2}
              isLoading={remove.isPending}
              onClick={() => pendingDelete && remove.mutate(pendingDelete.id)}
            >
              {t("action-delete")}
            </Button>
          </>
        }
      >
        <p className="text-fg-muted">
          {t("profile-delete-body", { name: pendingDelete?.name ?? "" })}
        </p>
      </Dialog>
    </div>
  );
}
