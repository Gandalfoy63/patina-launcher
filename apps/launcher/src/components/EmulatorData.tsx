import type { EmulatorConfig } from "@patina/bindings/EmulatorConfig";
import type { EmulatorDataStatus } from "@patina/bindings/EmulatorDataStatus";
import type { HardwarePreset } from "@patina/bindings/HardwarePreset";
import type { ShaderCache } from "@patina/bindings/ShaderCache";
import {
  Badge,
  Button,
  Dialog,
  EmptyState,
  Field,
  glideList,
  IconButton,
  Input,
  Select,
  Skeleton,
  Textarea,
} from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  CircleCheck,
  Cpu,
  Download,
  Pencil,
  Plus,
  RotateCcw,
  Share2,
  SlidersHorizontal,
  ThumbsDown,
  ThumbsUp,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes, formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys, useDepotStatus } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";
import { PressIconButton } from "./PressButton";

const MAX_TITLE_CHARACTERS = 100;
const MAX_NOTES_CHARACTERS = 2000;
const MAX_VARIANTS = 4;
const ANY_PRESET = "any";
const PRESETS: HardwarePreset[] = ["steam_deck", "low_end", "high_end"];

/** Shader caches and emulator settings people share for this game. */
export function EmulatorData({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const status = useQuery({
    queryKey: keys.emulatorData(gameId),
    queryFn: () => api.getEmulatorData(gameId),
  });
  if (status.isPending) return <Skeleton className="h-40" />;
  if (status.isLoadingError) {
    return <QueryError error={status.error} onRetry={() => void status.refetch()} />;
  }
  const data = status.data;
  return (
    <div className="flex flex-col gap-6">
      <p className="flex items-center gap-2 text-fg-muted text-sm">
        <Cpu aria-hidden size={14} />
        {t("emulator-data-hardware", {
          emulator: data.emulator_name,
          preset: t(`emulator-data-preset-${data.hardware.preset}`),
          gpu:
            data.hardware.gpu_name ?? data.hardware.gpu?.driver ?? t("emulator-data-gpu-unknown"),
        })}
      </p>
      <ShaderCaches gameId={gameId} data={data} />
      <EmulatorSettings gameId={gameId} data={data} />
    </div>
  );
}

function ShaderCaches({ gameId, data }: { gameId: string; data: EmulatorDataStatus }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const isLinked = useDepotStatus().data?.is_linked ?? false;
  const cache = data.cache;
  const canBrowse = isLinked && cache !== null && data.emulator_version !== null;
  const caches = useQuery({
    queryKey: keys.shaderCaches(gameId),
    queryFn: () => api.listShaderCaches(gameId),
    enabled: canBrowse,
  });
  const refresh = () => client.invalidateQueries({ queryKey: keys.emulatorData(gameId) });
  const share = useMutation({
    mutationFn: () => api.shareShaderCache(gameId),
    onSuccess: refresh,
  });
  const restore = useMutation({
    mutationFn: () => api.restoreShaderCache(gameId),
    onSuccess: refresh,
  });
  return (
    <section aria-labelledby="shader-cache-heading" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 id="shader-cache-heading" className="font-semibold text-fg">
          {t("emulator-data-cache-title")}
        </h3>
        {cache && (
          <div className="flex flex-wrap gap-2">
            {cache.has_backup && (
              <Button
                variant="ghost"
                icon={RotateCcw}
                isLoading={restore.isPending}
                onClick={() => restore.mutate()}
              >
                {t("emulator-data-cache-restore")}
              </Button>
            )}
            {isLinked && (
              <Button
                icon={Share2}
                isLoading={share.isPending}
                disabled={cache.size_bytes === 0 || data.emulator_version === null}
                onClick={() => share.mutate()}
              >
                {t("emulator-data-cache-share")}
              </Button>
            )}
          </div>
        )}
      </div>
      {cache === null ? (
        <p className="text-fg-muted text-sm">{t("emulator-data-cache-unsupported")}</p>
      ) : (
        <p className="flex flex-wrap items-center gap-2 text-fg-muted text-sm">
          <span className="tabular-nums">
            {cache.size_bytes > 0
              ? t("emulator-data-cache-local", { size: formatBytes(locale, cache.size_bytes) })
              : t("emulator-data-cache-local-empty")}
          </span>
          {cache.is_gpu_specific && <Badge>{t("emulator-data-cache-gpu-specific")}</Badge>}
        </p>
      )}
      {share.isSuccess && (
        <p role="status" className="flex items-center gap-2 text-fg text-sm">
          <CircleCheck aria-hidden size={14} className="text-success" />
          {t("emulator-data-cache-shared")}
        </p>
      )}
      {[share, restore].map(
        (mutation) =>
          mutation.isError && (
            <p key={mutation === share ? "share" : "restore"} role="alert" className="text-danger">
              {describeError(t, mutation.error)}
            </p>
          ),
      )}
      {cache && isLinked && data.emulator_version === null && (
        <p className="text-fg-muted text-sm">{t("emulator-data-system-copy")}</p>
      )}
      {canBrowse && caches.isPending && <Skeleton className="h-16" />}
      {canBrowse && caches.isLoadingError && (
        <QueryError error={caches.error} onRetry={() => void caches.refetch()} />
      )}
      {canBrowse && caches.data?.length === 0 && (
        <EmptyState
          icon={Zap}
          title={t("emulator-data-cache-empty")}
          description={t("emulator-data-cache-empty-hint", {
            version: data.emulator_version ?? "",
          })}
        />
      )}
      {caches.data && caches.data.length > 0 && (
        <ul
          ref={glideList}
          className="fade-in flex flex-col divide-y divide-border rounded-md border border-border"
        >
          {caches.data.map((shared) => (
            <CacheRow key={shared.id} gameId={gameId} cache={shared} />
          ))}
        </ul>
      )}
    </section>
  );
}

function CacheRow({ gameId, cache }: { gameId: string; cache: ShaderCache }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const install = useMutation({
    mutationFn: () => api.installShaderCache(gameId, cache.id),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.emulatorData(gameId) }),
  });
  const remove = useMutation({
    mutationFn: () => api.deleteShaderCache(cache.id),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.shaderCaches(gameId) }),
  });
  return (
    <li className="flex flex-col gap-2 p-3">
      <div className="flex flex-wrap items-center gap-3">
        <div className="min-w-0 flex-1">
          <p className="text-fg">
            {cache.is_mine
              ? t("emulator-data-cache-mine")
              : t("emulator-data-by", { name: cache.uploader_name })}
          </p>
          <p className="text-fg-muted text-sm tabular-nums">
            {formatBytes(locale, cache.size_bytes)}
            {" · "}
            {cache.gpu ? cache.gpu.driver : t("emulator-data-cache-any-gpu")}
            {" · "}
            {formatRelativeTime(locale, cache.created_at)}
          </p>
        </div>
        {cache.is_mine && (
          <IconButton
            icon={Trash2}
            label={t("emulator-data-cache-delete")}
            onClick={() => remove.mutate()}
          />
        )}
        <Button
          variant="primary"
          icon={Download}
          isLoading={install.isPending}
          disabled={install.isSuccess}
          onClick={() => install.mutate()}
        >
          {t("emulator-data-cache-install")}
        </Button>
      </div>
      {install.isSuccess && (
        <p role="status" className="flex items-center gap-2 text-fg text-sm">
          <CircleCheck aria-hidden size={14} className="text-success" />
          {t("emulator-data-cache-installed")}
        </p>
      )}
      {(install.isError || remove.isError) && (
        <p role="alert" className="text-danger">
          {describeError(t, install.error ?? remove.error)}
        </p>
      )}
    </li>
  );
}

function EmulatorSettings({ gameId, data }: { gameId: string; data: EmulatorDataStatus }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const isLinked = useDepotStatus().data?.is_linked ?? false;
  const [editing, setEditing] = useState<EmulatorConfig | "new" | null>(null);
  const configs = useQuery({
    queryKey: keys.emulatorConfigs(gameId),
    queryFn: () => api.listEmulatorConfigs(gameId),
    enabled: isLinked && data.can_use_settings,
  });
  const clear = useMutation({
    mutationFn: () => api.clearEmulatorConfig(gameId),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.emulatorData(gameId) }),
  });
  const applied = data.applied;
  return (
    <section aria-labelledby="emulator-settings-heading" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 id="emulator-settings-heading" className="font-semibold text-fg">
          {t("emulator-data-settings-title")}
        </h3>
        {isLinked && data.can_use_settings && (
          <Button icon={Share2} onClick={() => setEditing("new")}>
            {t("emulator-data-settings-share")}
          </Button>
        )}
      </div>
      {!data.can_use_settings && (
        <p className="text-fg-muted text-sm">{t("emulator-data-settings-unsupported")}</p>
      )}
      {applied && (
        <div
          // Settings from another person replace these: the block arrives again.
          key={applied.config_id}
          className="reveal-in flex flex-col gap-2 rounded-md border border-accent p-3"
        >
          <div className="flex flex-wrap items-center gap-2">
            <CircleCheck aria-hidden size={16} className="text-success" />
            <p className="min-w-0 flex-1 text-fg">
              {t("emulator-data-settings-active", { title: applied.title })}
            </p>
            <Badge tone="accent">{presetLabel(t, applied.variant.preset)}</Badge>
            <Button
              variant="ghost"
              icon={X}
              isLoading={clear.isPending}
              onClick={() => clear.mutate()}
            >
              {t("emulator-data-settings-turn-off")}
            </Button>
          </div>
          <p className="text-fg-muted text-sm">
            {t("emulator-data-settings-active-hint", {
              when: formatRelativeTime(locale, applied.applied_at),
            })}
          </p>
          <pre className="overflow-x-auto rounded-sm bg-surface p-2 text-fg-muted text-xs">
            {applied.text}
          </pre>
        </div>
      )}
      {clear.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, clear.error)}
        </p>
      )}
      {configs.isPending && configs.fetchStatus !== "idle" && <Skeleton className="h-16" />}
      {configs.isLoadingError && (
        <QueryError error={configs.error} onRetry={() => void configs.refetch()} />
      )}
      {configs.data?.length === 0 && (
        <EmptyState
          icon={SlidersHorizontal}
          title={t("emulator-data-settings-empty")}
          description={t("emulator-data-settings-empty-hint")}
        />
      )}
      {configs.data && configs.data.length > 0 && (
        <ul
          ref={glideList}
          className="fade-in flex flex-col divide-y divide-border rounded-md border border-border"
        >
          {configs.data.map((config) => (
            <ConfigRow
              key={config.id}
              gameId={gameId}
              config={config}
              isActive={applied?.config_id === config.id}
              onEdit={() => setEditing(config)}
            />
          ))}
        </ul>
      )}
      <Dialog
        isOpen={editing !== null}
        title={
          editing === "new" ? t("emulator-data-settings-share") : t("emulator-data-settings-edit")
        }
        closeLabel={t("action-close")}
        onClose={() => setEditing(null)}
        size="lg"
      >
        {editing !== null && (
          <ConfigForm
            gameId={gameId}
            config={editing === "new" ? null : editing}
            initialText={applied?.text ?? ""}
            onClose={() => setEditing(null)}
          />
        )}
      </Dialog>
    </section>
  );
}

function presetLabel(t: ReturnType<typeof useI18n>["t"], preset: HardwarePreset | null) {
  return preset ? t(`emulator-data-preset-${preset}`) : t("emulator-data-preset-any");
}

function ConfigRow({
  gameId,
  config,
  isActive,
  onEdit,
}: {
  gameId: string;
  config: EmulatorConfig;
  isActive: boolean;
  onEdit: () => void;
}) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const apply = useMutation({
    mutationFn: () => api.applyEmulatorConfig(gameId, config.id),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.emulatorData(gameId) }),
  });
  const rate = useMutation({
    mutationFn: (isPositive: boolean | null) => api.rateEmulatorConfig(config.id, isPositive),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.emulatorConfigs(gameId) }),
  });
  const remove = useMutation({
    mutationFn: () => api.deleteEmulatorConfig(config.id),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.emulatorConfigs(gameId) }),
  });
  const vote = (isPositive: boolean) =>
    rate.mutate(config.my_rating === isPositive ? null : isPositive);
  const error = apply.error ?? rate.error ?? remove.error;
  return (
    <li className="flex flex-col gap-2 p-3">
      <div className="flex flex-wrap items-center gap-3">
        <div className="min-w-0 flex-1">
          <p className="font-semibold text-fg">{config.title}</p>
          <p className="text-fg-muted text-sm">
            {config.is_mine
              ? t("emulator-data-settings-mine")
              : t("emulator-data-by", { name: config.author_name })}
            {" · "}
            {formatRelativeTime(locale, config.updated_at)}
          </p>
        </div>
        <div className="flex items-center gap-1">
          <PressIconButton
            icon={ThumbsUp}
            label={t("emulator-data-rate-up", { count: config.positive })}
            isPressed={config.my_rating === true}
            disabled={config.is_mine}
            onClick={() => vote(true)}
          />
          <span className="text-fg-muted text-sm tabular-nums">{config.positive}</span>
          <PressIconButton
            icon={ThumbsDown}
            label={t("emulator-data-rate-down", { count: config.negative })}
            isPressed={config.my_rating === false}
            disabled={config.is_mine}
            onClick={() => vote(false)}
          />
          <span className="text-fg-muted text-sm tabular-nums">{config.negative}</span>
        </div>
        {config.is_mine && (
          <>
            <IconButton icon={Pencil} label={t("emulator-data-settings-edit")} onClick={onEdit} />
            <IconButton
              icon={Trash2}
              label={t("emulator-data-settings-delete")}
              onClick={() => remove.mutate()}
            />
          </>
        )}
        <Button
          icon={isActive ? CircleCheck : SlidersHorizontal}
          className="icon-land"
          isLoading={apply.isPending}
          disabled={isActive}
          onClick={() => apply.mutate()}
        >
          {isActive ? t("emulator-data-settings-in-use") : t("emulator-data-settings-use")}
        </Button>
      </div>
      <div className="flex flex-wrap gap-2">
        {config.variants.map((variant) => (
          <Badge key={variant.preset ?? ANY_PRESET}>{presetLabel(t, variant.preset)}</Badge>
        ))}
      </div>
      {config.notes && <p className="whitespace-pre-line text-fg-muted text-sm">{config.notes}</p>}
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}
    </li>
  );
}

type VariantDraft = { key: number; preset: string; text: string };

function renderVariant(settings: EmulatorConfig["variants"][number]["settings"]): string {
  let section: string | null = null;
  const lines: string[] = [];
  for (const setting of settings) {
    if (setting.section !== section && setting.section !== "") {
      if (section !== null) lines.push("");
      lines.push(`[${setting.section}]`);
    }
    section = setting.section;
    lines.push(`${setting.key} = ${setting.value}`);
  }
  return lines.join("\n");
}

function ConfigForm({
  gameId,
  config,
  initialText,
  onClose,
}: {
  gameId: string;
  config: EmulatorConfig | null;
  initialText: string;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [title, setTitle] = useState(config?.title ?? "");
  const [notes, setNotes] = useState(config?.notes ?? "");
  const [variants, setVariants] = useState<VariantDraft[]>(() =>
    config
      ? config.variants.map((variant, index) => ({
          key: index,
          preset: variant.preset ?? ANY_PRESET,
          text: renderVariant(variant.settings),
        }))
      : [{ key: 0, preset: ANY_PRESET, text: initialText }],
  );
  const save = useMutation({
    mutationFn: () => {
      const draft = {
        title,
        notes,
        variants: variants.map((variant) => ({
          preset: variant.preset === ANY_PRESET ? null : (variant.preset as HardwarePreset),
          text: variant.text,
        })),
      };
      return config
        ? api.updateEmulatorConfig(gameId, config.id, draft)
        : api.shareEmulatorConfig(gameId, draft);
    },
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: keys.emulatorConfigs(gameId) });
      onClose();
    },
  });
  const usedPresets = new Set(variants.map((variant) => variant.preset));
  const presetOptions = [ANY_PRESET, ...PRESETS].map((preset) => ({
    value: preset,
    label: presetLabel(t, preset === ANY_PRESET ? null : (preset as HardwarePreset)),
  }));
  const update = (key: number, change: Partial<VariantDraft>) =>
    setVariants((current) =>
      current.map((variant) => (variant.key === key ? { ...variant, ...change } : variant)),
    );
  const addVariant = () => {
    const preset = [ANY_PRESET, ...PRESETS].find((candidate) => !usedPresets.has(candidate));
    if (!preset) return;
    setVariants((current) => [
      ...current,
      { key: Math.max(...current.map((variant) => variant.key)) + 1, preset, text: "" },
    ]);
  };
  const hasDuplicates = usedPresets.size !== variants.length;
  const isComplete =
    title.trim() !== "" &&
    !hasDuplicates &&
    variants.every((variant) => variant.text.trim() !== "");
  return (
    <form
      className="flex flex-col gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        if (isComplete) save.mutate();
      }}
    >
      <p className="text-fg-muted">{t("emulator-data-settings-form-hint")}</p>
      <Field label={t("emulator-data-settings-name")}>
        {(id) => (
          <Input
            id={id}
            value={title}
            maxLength={MAX_TITLE_CHARACTERS}
            onChange={(event) => setTitle(event.target.value)}
          />
        )}
      </Field>
      <Field label={t("emulator-data-settings-notes")}>
        {(id) => (
          <Textarea
            id={id}
            rows={3}
            value={notes}
            maxLength={MAX_NOTES_CHARACTERS}
            onChange={(event) => setNotes(event.target.value)}
          />
        )}
      </Field>
      {variants.map((variant) => (
        <fieldset
          key={variant.key}
          className="reveal-in flex flex-col gap-2 rounded-md border border-border p-3"
        >
          <legend className="sr-only">{t("emulator-data-settings-variant")}</legend>
          <div className="flex items-center gap-2">
            <Select
              aria-label={t("emulator-data-settings-preset")}
              value={variant.preset}
              onChange={(preset) => update(variant.key, { preset })}
              options={presetOptions}
              className="flex-1"
            />
            {variants.length > 1 && (
              <IconButton
                icon={X}
                label={t("emulator-data-settings-remove-variant")}
                onClick={() =>
                  setVariants((current) => current.filter((item) => item.key !== variant.key))
                }
              />
            )}
          </div>
          <Textarea
            aria-label={t("emulator-data-settings-values")}
            rows={6}
            spellCheck={false}
            className="font-mono text-xs"
            placeholder={t("emulator-data-settings-values-placeholder")}
            value={variant.text}
            onChange={(event) => update(variant.key, { text: event.target.value })}
          />
        </fieldset>
      ))}
      {hasDuplicates && (
        <p role="alert" className="text-danger text-sm">
          {t("emulator-data-settings-duplicate-preset")}
        </p>
      )}
      {variants.length < MAX_VARIANTS && (
        <div>
          <Button type="button" variant="ghost" icon={Plus} onClick={addVariant}>
            {t("emulator-data-settings-add-variant")}
          </Button>
        </div>
      )}
      {save.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, save.error)}
        </p>
      )}
      <div className="flex justify-end">
        <Button type="submit" icon={Share2} isLoading={save.isPending} disabled={!isComplete}>
          {config ? t("emulator-data-settings-save") : t("emulator-data-settings-publish")}
        </Button>
      </div>
    </form>
  );
}
