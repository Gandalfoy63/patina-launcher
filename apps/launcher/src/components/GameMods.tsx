import type { GameMods as GameModsData } from "@patina/bindings/GameMods";
import type { InstalledMod } from "@patina/bindings/InstalledMod";
import type { ModSupport } from "@patina/bindings/ModSupport";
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
  Switch,
} from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ArrowDown,
  ArrowUp,
  Check,
  Copy,
  FilePlus,
  Info,
  Layers,
  PackageSearch,
  Pencil,
  Plus,
  ShieldAlert,
  Trash2,
  TriangleAlert,
} from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes } from "../lib/format";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";
import { ModioBrowser } from "./ModioBrowser";
import { Modpacks } from "./Modpacks";
import { NexusPanel } from "./NexusPanel";

const ARCHIVE_EXTENSIONS = ["zip", "7z"];

/** Why mods cannot apply, as a Fluent message id. */
const UNSUPPORTED_MESSAGES: Record<Exclude<ModSupport, "ready">, string> = {
  not_installed: "mods-not-installed",
  emulated: "mods-emulated",
  store_client: "mods-store-client",
  anti_cheat: "mods-anti-cheat",
  unsupported: "mods-unsupported",
};

/**
 * A game's mods: install from an archive, enable, order, and mod profiles
 * to switch between setups. Patina shows the enabled mods to the game when
 * it starts it; the game folder is never changed.
 */
export function GameMods({ gameId, gameKey }: { gameId: string; gameKey: string }) {
  const { t } = useI18n();
  const mods = useQuery({
    queryKey: keys.gameMods(gameId),
    queryFn: () => api.getGameMods(gameId),
  });
  if (mods.isPending) return <Skeleton className="h-32" />;
  if (mods.isLoadingError)
    return <QueryError error={mods.error} onRetry={() => void mods.refetch()} />;
  if (mods.data.support !== "ready") {
    const isAntiCheat = mods.data.support === "anti_cheat";
    const Icon = isAntiCheat ? ShieldAlert : Info;
    return (
      <p className="flex items-start gap-2 text-fg-muted">
        <Icon
          aria-hidden
          size={16}
          className={isAntiCheat ? "mt-0.5 shrink-0 text-warning" : "mt-0.5 shrink-0"}
        />
        {t(UNSUPPORTED_MESSAGES[mods.data.support])}
      </p>
    );
  }
  return <ReadyMods gameId={gameId} gameKey={gameKey} data={mods.data} />;
}

function ReadyMods({
  gameId,
  gameKey,
  data,
}: {
  gameId: string;
  gameKey: string;
  data: GameModsData;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const refresh = () => client.invalidateQueries({ queryKey: keys.gameMods(gameId) });
  const change = useMutation({
    mutationFn: (run: () => Promise<void>) => run(),
    onSettled: refresh,
  });
  const [isAdding, setIsAdding] = useState(false);
  const [isBrowsing, setIsBrowsing] = useState(false);

  const order = data.mods.map((mod) => mod.id);
  const move = (index: number, offset: number) => {
    const next = [...order];
    const [moved] = next.splice(index, 1);
    if (moved === undefined) return;
    next.splice(index + offset, 0, moved);
    change.mutate(() => api.setModOrder(gameId, next));
  };

  return (
    <div className="flex flex-col gap-4">
      <ProfileBar
        gameId={gameId}
        data={data}
        onChange={(run) => change.mutate(run)}
        isBusy={change.isPending}
      />
      <p className="text-fg-muted">{t(data.is_emulated ? "mods-hint-emulated" : "mods-hint")}</p>
      {data.mods.some((mod) => mod.is_cheat) && (
        <p className="flex items-start gap-2 text-fg-muted">
          <Info aria-hidden size={16} className="mt-0.5 shrink-0" />
          {t("mods-cheats-hint")}
        </p>
      )}

      {data.mods.length === 0 ? (
        <EmptyState
          icon={Layers}
          title={t("mods-empty")}
          description={t("mods-empty-hint")}
          action={
            <AddButtons
              onAdd={() => setIsAdding(true)}
              onBrowse={data.is_emulated ? undefined : () => setIsBrowsing(true)}
            />
          }
        />
      ) : (
        <>
          <ol
            ref={glideList}
            className="quiet-busy flex flex-col divide-y divide-border rounded-md border border-border"
          >
            {data.mods.map((mod, index) => (
              <ModRow
                key={mod.id}
                mod={mod}
                data={data}
                isFirst={index === 0}
                isLast={index === data.mods.length - 1}
                isBusy={change.isPending}
                onToggle={(isEnabled) =>
                  change.mutate(() => api.setModEnabled(gameId, mod.id, isEnabled))
                }
                onMove={(offset) => move(index, offset)}
                onRemove={() => change.mutate(() => api.removeMod(gameId, mod.id))}
              />
            ))}
          </ol>
          <AddButtons
            onAdd={() => setIsAdding(true)}
            onBrowse={data.is_emulated ? undefined : () => setIsBrowsing(true)}
          />
        </>
      )}

      {change.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, change.error)}
        </p>
      )}
      {data.conflicts.length > 0 && <Conflicts data={data} />}
      {data.steam_launch_option && <SteamLaunchOption option={data.steam_launch_option} />}
      {!data.is_emulated && <NexusPanel gameId={gameId} />}
      {!data.is_emulated && <Modpacks gameId={gameId} gameKey={gameKey} />}
      <ModioBrowser gameId={gameId} isOpen={isBrowsing} onClose={() => setIsBrowsing(false)} />
      <AddModDialog
        gameId={gameId}
        isEmulated={data.is_emulated}
        isOpen={isAdding}
        onClose={() => setIsAdding(false)}
        onAdded={refresh}
      />
    </div>
  );
}

function AddButtons({ onAdd, onBrowse }: { onAdd: () => void; onBrowse?: () => void }) {
  const { t } = useI18n();
  return (
    <div className="flex flex-wrap gap-2">
      {onBrowse && (
        <Button icon={PackageSearch} onClick={onBrowse}>
          {t("mods-browse-modio")}
        </Button>
      )}
      <Button variant={onBrowse ? "ghost" : "secondary"} icon={FilePlus} onClick={onAdd}>
        {t("mods-add")}
      </Button>
    </div>
  );
}

function ModRow({
  mod,
  data,
  isFirst,
  isLast,
  isBusy,
  onToggle,
  onMove,
  onRemove,
}: {
  mod: InstalledMod;
  data: GameModsData;
  isFirst: boolean;
  isLast: boolean;
  isBusy: boolean;
  onToggle: (isEnabled: boolean) => void;
  onMove: (offset: number) => void;
  onRemove: () => void;
}) {
  const { locale, t } = useI18n();
  const wins = data.conflicts.filter((conflict) => conflict.winner === mod.id).length;
  const loses = data.conflicts.filter((conflict) => conflict.hidden.includes(mod.id)).length;
  return (
    <li className="flex items-center gap-3 px-3 py-2">
      <div className="min-w-0 flex-1">
        <Switch
          label={mod.name}
          description={[
            mod.version,
            t("mods-files", { count: mod.file_count }),
            formatBytes(locale, mod.size_bytes),
          ]
            .filter(Boolean)
            .join(" · ")}
          checked={mod.is_enabled}
          disabled={isBusy}
          onChange={onToggle}
        />
        {mod.is_cheat && (
          <Badge tone="warning" icon={TriangleAlert} className="mt-1">
            {t("mods-cheat")}
          </Badge>
        )}
        {mod.is_enabled && (wins > 0 || loses > 0) && (
          <p className="reveal-in mt-1 flex items-center gap-2 text-fg-muted text-sm">
            <TriangleAlert aria-hidden size={14} className="shrink-0 text-warning" />
            {[
              wins > 0 ? t("mods-overrides", { count: wins }) : null,
              loses > 0 ? t("mods-overridden", { count: loses }) : null,
            ]
              .filter(Boolean)
              .join(" · ")}
          </p>
        )}
      </div>
      <IconButton
        icon={ArrowUp}
        label={t("mods-move-up")}
        disabled={isFirst || isBusy}
        onClick={() => onMove(-1)}
      />
      <IconButton
        icon={ArrowDown}
        label={t("mods-move-down")}
        disabled={isLast || isBusy}
        onClick={() => onMove(1)}
      />
      <IconButton
        icon={Trash2}
        label={t("mods-remove", { name: mod.name })}
        disabled={isBusy}
        onClick={onRemove}
      />
    </li>
  );
}

function ProfileBar({
  gameId,
  data,
  onChange,
  isBusy,
}: {
  gameId: string;
  data: GameModsData;
  onChange: (run: () => Promise<void>) => void;
  isBusy: boolean;
}) {
  const { t } = useI18n();
  const [dialog, setDialog] = useState<"create" | "rename" | null>(null);
  const active = data.profiles.find((profile) => profile.is_active);
  return (
    <div className="flex flex-wrap items-center gap-2">
      <Select
        aria-label={t("mods-profile")}
        options={data.profiles.map((profile) => ({
          value: String(profile.id),
          label: profile.name,
        }))}
        value={active ? String(active.id) : ""}
        disabled={isBusy}
        onChange={(value) => onChange(() => api.activateModProfile(gameId, Number(value)))}
        className="w-56"
      />
      <Button variant="ghost" icon={Plus} onClick={() => setDialog("create")}>
        {t("mods-profile-new")}
      </Button>
      {active && (
        <Button variant="ghost" icon={Pencil} onClick={() => setDialog("rename")}>
          {t("mods-profile-rename")}
        </Button>
      )}
      {active && data.profiles.length > 1 && (
        <Button
          variant="danger"
          icon={Trash2}
          disabled={isBusy}
          onClick={() => onChange(() => api.deleteModProfile(gameId, active.id))}
        >
          {t("mods-profile-delete")}
        </Button>
      )}
      <ProfileNameDialog
        key={dialog ?? "closed"}
        isOpen={dialog !== null}
        title={t(dialog === "rename" ? "mods-profile-rename" : "mods-profile-new")}
        initialName={dialog === "rename" ? (active?.name ?? "") : ""}
        onClose={() => setDialog(null)}
        onSave={(name) =>
          dialog === "rename" && active
            ? api.renameModProfile(gameId, active.id, name)
            : api.createModProfile(gameId, name)
        }
        gameId={gameId}
      />
    </div>
  );
}

function ProfileNameDialog({
  gameId,
  isOpen,
  title,
  initialName,
  onClose,
  onSave,
}: {
  gameId: string;
  isOpen: boolean;
  title: string;
  initialName: string;
  onClose: () => void;
  onSave: (name: string) => Promise<void>;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [name, setName] = useState(initialName);
  const save = useMutation({
    mutationFn: () => onSave(name),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: keys.gameMods(gameId) });
      onClose();
    },
  });
  return (
    <Dialog
      isOpen={isOpen}
      title={title}
      closeLabel={t("action-close")}
      onClose={onClose}
      footer={
        <Button
          isLoading={save.isPending}
          disabled={name.trim().length === 0}
          onClick={() => save.mutate()}
        >
          {t("action-save")}
        </Button>
      }
    >
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (name.trim().length > 0) save.mutate();
        }}
      >
        <Field label={t("mods-profile-name")}>
          {(id) => (
            <Input
              id={id}
              value={name}
              maxLength={60}
              onChange={(event) => setName(event.target.value)}
            />
          )}
        </Field>
      </form>
      {save.isError && (
        <p role="alert" className="mt-3 text-danger">
          {describeError(t, save.error)}
        </p>
      )}
    </Dialog>
  );
}

function AddModDialog({
  gameId,
  isEmulated,
  isOpen,
  onClose,
  onAdded,
}: {
  gameId: string;
  isEmulated: boolean;
  isOpen: boolean;
  onClose: () => void;
  onAdded: () => void;
}) {
  const { t } = useI18n();
  const [subfolder, setSubfolder] = useState("");
  const install = useMutation({
    mutationFn: async () => {
      const picked = await open({
        multiple: false,
        title: t("mods-pick"),
        filters: [{ name: t("mods-archive"), extensions: ARCHIVE_EXTENSIONS }],
      });
      if (typeof picked !== "string") return false;
      await api.installModFile(gameId, picked, subfolder.trim() || null);
      return true;
    },
    onSuccess: (isInstalled) => {
      if (!isInstalled) return;
      onAdded();
      setSubfolder("");
      onClose();
    },
  });
  return (
    <Dialog
      isOpen={isOpen}
      title={t("mods-add")}
      closeLabel={t("action-close")}
      onClose={onClose}
      footer={
        <Button
          icon={FilePlus}
          isLoading={install.isPending}
          onClick={() => install.mutate()}
          data-autofocus
        >
          {t("mods-pick")}
        </Button>
      }
    >
      {isEmulated ? (
        <p className="text-fg-muted">{t("mods-add-emulated-hint")}</p>
      ) : (
        <Field label={t("mods-subfolder")} description={t("mods-subfolder-hint")}>
          {(id) => (
            <Input
              id={id}
              value={subfolder}
              placeholder="Data"
              onChange={(event) => setSubfolder(event.target.value)}
            />
          )}
        </Field>
      )}
      {install.isError && (
        <p role="alert" className="mt-3 text-danger">
          {describeError(t, install.error)}
        </p>
      )}
    </Dialog>
  );
}

function Conflicts({ data }: { data: GameModsData }) {
  const { t } = useI18n();
  const names = new Map(data.mods.map((mod) => [mod.id, mod.name]));
  return (
    <details className="rounded-md border border-border px-3 py-2">
      <summary className="flex cursor-pointer items-center gap-2 text-fg">
        <TriangleAlert aria-hidden size={16} className="shrink-0 text-warning" />
        {t("mods-conflicts", { count: data.conflicts.length })}
      </summary>
      <ul className="mt-2 flex flex-col gap-1 text-fg-muted text-sm">
        {data.conflicts.map((conflict) => (
          <li key={conflict.path} className="break-all">
            {t("mods-conflict-line", {
              path: conflict.path,
              name: names.get(conflict.winner) ?? "",
            })}
          </li>
        ))}
      </ul>
    </details>
  );
}

function SteamLaunchOption({ option }: { option: string }) {
  const { t } = useI18n();
  const copy = useMutation({ mutationFn: () => navigator.clipboard.writeText(option) });
  return (
    <div className="flex flex-col gap-2">
      <p className="text-fg-muted">{t("mods-steam-hint")}</p>
      <div className="flex items-center gap-2">
        <code className="min-w-0 flex-1 truncate rounded-sm bg-surface-raised px-2 py-1 text-sm">
          {option}
        </code>
        <Button
          variant="secondary"
          icon={copy.isSuccess ? Check : Copy}
          className="icon-land"
          onClick={() => copy.mutate()}
        >
          <span key={copy.isSuccess ? "copied" : "copy"} className="swap-in">
            {copy.isSuccess ? t("mods-copied") : t("mods-copy")}
          </span>
        </Button>
      </div>
    </div>
  );
}
