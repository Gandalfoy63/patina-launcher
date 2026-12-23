import type { LibraryFolder } from "@patina/bindings/LibraryFolder";
import type { Platform } from "@patina/bindings/Platform";
import type { PlatformFolderPreset } from "@patina/bindings/PlatformFolderPreset";
import { Button, Checkbox, Dialog, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery } from "@tanstack/react-query";
import { FolderTree } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

type Maker = "nintendo" | "playstation" | "xbox" | "sega";

const MAKERS: readonly Maker[] = ["nintendo", "playstation", "xbox", "sega"];

const MAKER_OF: Record<Platform, Maker | null> = {
  pc: null,
  switch: "nintendo",
  n3ds: "nintendo",
  wii_u: "nintendo",
  game_cube: "nintendo",
  wii: "nintendo",
  nds: "nintendo",
  n64: "nintendo",
  nes: "nintendo",
  snes: "nintendo",
  gb: "nintendo",
  gbc: "nintendo",
  gba: "nintendo",
  ps1: "playstation",
  ps2: "playstation",
  ps3: "playstation",
  ps4: "playstation",
  psp: "playstation",
  ps5: "playstation",
  xbox360: "xbox",
  xbox_series: "xbox",
  genesis: "sega",
  saturn: "sega",
  dreamcast: "sega",
};

/** Creates `<platform>/<format>/` folders in one library folder. */
export function PlatformFoldersDialog({
  folder,
  onClose,
}: {
  folder: LibraryFolder | null;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const isOpen = folder !== null;
  const presets = useQuery({
    queryKey: keys.platformFolderPresets,
    queryFn: api.listPlatformFolderPresets,
    enabled: isOpen,
    staleTime: Number.POSITIVE_INFINITY,
  });
  const [selected, setSelected] = useState<Set<Platform>>(new Set());
  const [withFormats, setWithFormats] = useState(true);
  const create = useMutation({
    mutationFn: () => {
      if (!folder) throw new Error("no library folder");
      return api.createPlatformFolders(folder.id, [...selected], withFormats);
    },
  });
  const { reset } = create;
  const presetRowRef = useRef<HTMLDivElement>(null);
  const doneRef = useRef<HTMLButtonElement>(null);
  // The create button unmounts on success; keep keyboard and controller focus in the dialog.
  useEffect(() => {
    if (create.isSuccess) doneRef.current?.focus();
  }, [create.isSuccess]);

  // Every console starts selected each time the dialog opens, before it is painted.
  useLayoutEffect(() => {
    if (!isOpen || !presets.data) return;
    setSelected(new Set(presets.data.map((preset) => preset.platform)));
    setWithFormats(true);
    reset();
  }, [isOpen, presets.data, reset]);
  useEffect(() => {
    if (!isOpen || !presets.data) return;
    // The list arrives after the dialog opened and focused its close button.
    presetRowRef.current?.querySelector("button")?.focus();
  }, [isOpen, presets.data]);

  const all = presets.data ?? [];
  const folderCount = all
    .filter((preset) => selected.has(preset.platform))
    .reduce((total, preset) => total + 1 + (withFormats ? preset.formats.length : 0), 0);

  const choose = (platforms: Platform[]) => setSelected(new Set(platforms));
  const toggle = (platform: Platform, isChecked: boolean) =>
    setSelected((current) => {
      const next = new Set(current);
      if (isChecked) next.add(platform);
      else next.delete(platform);
      return next;
    });

  return (
    <Dialog
      isOpen={isOpen}
      title={t("platform-folders-title")}
      closeLabel={t("action-cancel")}
      onClose={onClose}
      size="lg"
      footer={
        create.isSuccess ? (
          <Button ref={doneRef} variant="secondary" onClick={onClose}>
            {t("action-done")}
          </Button>
        ) : (
          <>
            <Button variant="ghost" onClick={onClose}>
              {t("action-cancel")}
            </Button>
            <Button
              variant="secondary"
              icon={FolderTree}
              isLoading={create.isPending}
              disabled={selected.size === 0}
              onClick={() => create.mutate()}
            >
              {t("action-create-folders", { count: folderCount })}
            </Button>
          </>
        )
      }
    >
      {folder && <p className="mb-4 truncate font-mono text-fg-muted text-sm">{folder.path}</p>}
      {presets.isPending && <Skeleton className="h-64" />}
      {presets.isLoadingError && (
        <QueryError error={presets.error} onRetry={() => void presets.refetch()} />
      )}
      {create.isSuccess && (
        <div aria-live="polite" className="fade-in flex flex-col gap-2 text-fg">
          <p>
            {t("platform-folders-result", {
              created: create.data.created,
              existing: create.data.existing,
            })}
          </p>
          {create.data.blocked.length > 0 && (
            <p className="text-warning">
              {t("platform-folders-blocked", { paths: create.data.blocked.join(", ") })}
            </p>
          )}
        </div>
      )}
      {presets.data && !create.isSuccess && (
        <div className="fade-in flex flex-col gap-5">
          <p className="text-fg-muted">{t("platform-folders-description")}</p>
          <div ref={presetRowRef} className="flex flex-wrap gap-2">
            <Button size="sm" onClick={() => choose(all.map((preset) => preset.platform))}>
              {t("platform-folders-preset-all")}
            </Button>
            {MAKERS.map((maker) => (
              <Button
                key={maker}
                size="sm"
                onClick={() =>
                  choose(
                    all
                      .filter((preset) => MAKER_OF[preset.platform] === maker)
                      .map((preset) => preset.platform),
                  )
                }
              >
                {t(`platform-folders-preset-${maker}`)}
              </Button>
            ))}
            <Button size="sm" variant="ghost" onClick={() => choose([])}>
              {t("platform-folders-preset-none")}
            </Button>
          </div>
          {MAKERS.map((maker) => (
            <MakerGroup
              key={maker}
              maker={maker}
              presets={all.filter((preset) => MAKER_OF[preset.platform] === maker)}
              selected={selected}
              withFormats={withFormats}
              onToggle={toggle}
            />
          ))}
          <Switch
            label={t("platform-folders-formats")}
            description={t("platform-folders-formats-description")}
            checked={withFormats}
            onChange={setWithFormats}
          />
        </div>
      )}
      {create.isError && (
        <p role="alert" className="reveal-in mt-3 text-danger">
          {describeError(t, create.error)}
        </p>
      )}
    </Dialog>
  );
}

function MakerGroup({
  maker,
  presets,
  selected,
  withFormats,
  onToggle,
}: {
  maker: Maker;
  presets: PlatformFolderPreset[];
  selected: Set<Platform>;
  withFormats: boolean;
  onToggle: (platform: Platform, isChecked: boolean) => void;
}) {
  const { t } = useI18n();
  if (presets.length === 0) return null;
  return (
    <fieldset className="flex flex-col gap-3">
      <legend className="mb-2 font-semibold text-fg-muted text-sm">
        {t(`platform-folders-preset-${maker}`)}
      </legend>
      <div className="grid grid-cols-2 gap-x-6 gap-y-3 lg:grid-cols-3">
        {presets.map((preset) => (
          <Checkbox
            key={preset.platform}
            label={platformLabel(t, preset.platform)}
            description={
              withFormats ? `${preset.folder}/  ${preset.formats.join(", ")}` : `${preset.folder}/`
            }
            checked={selected.has(preset.platform)}
            onChange={(isChecked) => onToggle(preset.platform, isChecked)}
          />
        ))}
      </div>
    </fieldset>
  );
}
