import type { ModpackInstall } from "@patina/bindings/ModpackInstall";
import type { ModpackSummary } from "@patina/bindings/ModpackSummary";
import {
  Badge,
  Button,
  cx,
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
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  CircleAlert,
  CircleCheck,
  Download,
  ExternalLink,
  FileText,
  Layers,
  Share2,
  ThumbsDown,
  ThumbsUp,
  Trash2,
  X,
} from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys, useDepotStatus } from "../lib/queries";
import { CommentThread, PersonLink } from "./CommentThread";
import { describeError, QueryError } from "./ErrorMessage";
import { PressButton } from "./PressButton";

const MAX_NAME_CHARACTERS = 80;
const MAX_DESCRIPTION_CHARACTERS = 4000;
const MAX_CONFIG_FILES = 50;
const NEW_MODPACK = "new";
/** Keeps the size of a button that turns from ghost to secondary, which has a border. */
const GHOST_BORDER = "border border-transparent";

/** Modpacks people shared on the Depot for this game, and sharing the active profile. */
export function Modpacks({ gameId, gameKey }: { gameId: string; gameKey: string }) {
  const { t } = useI18n();
  const isLinked = useDepotStatus().data?.is_linked ?? false;
  const [openId, setOpenId] = useState<number | null>(null);
  const [isSharing, setIsSharing] = useState(false);
  const modpacks = useQuery({
    queryKey: keys.modpacks(gameKey),
    queryFn: () => api.listModpacks(gameKey),
    enabled: isLinked,
  });
  if (!isLinked) return null;
  return (
    <section aria-labelledby="modpacks-heading" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 id="modpacks-heading" className="font-semibold text-fg">
          {t("modpacks-title")}
        </h3>
        <Button variant="secondary" icon={Share2} onClick={() => setIsSharing(true)}>
          {t("modpacks-share")}
        </Button>
      </div>
      {modpacks.isPending && <Skeleton className="h-20" />}
      {modpacks.isError && (
        <QueryError error={modpacks.error} onRetry={() => void modpacks.refetch()} />
      )}
      {modpacks.data?.length === 0 && (
        <EmptyState
          icon={Layers}
          title={t("modpacks-empty")}
          description={t("modpacks-empty-hint")}
        />
      )}
      {modpacks.data && modpacks.data.length > 0 && (
        <ul
          ref={glideList}
          className="fade-in flex flex-col divide-y divide-border rounded-md border border-border"
        >
          {modpacks.data.map((modpack) => (
            <ModpackRow key={modpack.id} modpack={modpack} onOpen={() => setOpenId(modpack.id)} />
          ))}
        </ul>
      )}
      <ModpackDetails
        gameId={gameId}
        gameKey={gameKey}
        modpackId={openId}
        onClose={() => setOpenId(null)}
      />
      <ShareDialog
        gameId={gameId}
        gameKey={gameKey}
        mine={(modpacks.data ?? []).filter((modpack) => modpack.is_mine)}
        isOpen={isSharing}
        onClose={() => setIsSharing(false)}
      />
    </section>
  );
}

function Rating({ modpack }: { modpack: ModpackSummary }) {
  const { t } = useI18n();
  return (
    <span className="flex items-center gap-3 text-fg-muted text-sm">
      <span className="flex items-center gap-1">
        <ThumbsUp aria-hidden size={14} />
        <span className="sr-only">{t("modpacks-positive")}</span>
        {modpack.positive}
      </span>
      <span className="flex items-center gap-1">
        <ThumbsDown aria-hidden size={14} />
        <span className="sr-only">{t("modpacks-negative")}</span>
        {modpack.negative}
      </span>
    </span>
  );
}

function ModpackRow({ modpack, onOpen }: { modpack: ModpackSummary; onOpen: () => void }) {
  const { locale, t } = useI18n();
  return (
    <li className="flex flex-wrap items-center gap-3 p-3">
      <div className="min-w-0 flex-1">
        <p className="font-semibold text-fg">{modpack.name}</p>
        <p className="text-fg-muted text-sm">
          {t("modpacks-by", { name: modpack.author.display_name })}
          {" · "}
          {t("modpacks-mod-count", { count: modpack.mod_count })}
          {modpack.game_version &&
            ` · ${t("modpacks-game-version", { version: modpack.game_version })}`}
          {" · "}
          {formatRelativeTime(locale, modpack.updated_at)}
        </p>
      </div>
      <Rating modpack={modpack} />
      <Button variant="secondary" onClick={onOpen}>
        {t("modpacks-view")}
      </Button>
    </li>
  );
}

function ModpackDetails({
  gameId,
  gameKey,
  modpackId,
  onClose,
}: {
  gameId: string;
  gameKey: string;
  modpackId: number | null;
  onClose: () => void;
}) {
  const { t } = useI18n();
  return (
    <Dialog
      isOpen={modpackId !== null}
      title={t("modpacks-details")}
      closeLabel={t("action-close")}
      onClose={onClose}
      size="lg"
    >
      {modpackId !== null && (
        <ModpackBody gameId={gameId} gameKey={gameKey} modpackId={modpackId} onClose={onClose} />
      )}
    </Dialog>
  );
}

function ModpackBody({
  gameId,
  gameKey,
  modpackId,
  onClose,
}: {
  gameId: string;
  gameKey: string;
  modpackId: number;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const modpack = useQuery({
    queryKey: keys.modpack(modpackId),
    queryFn: () => api.getModpack(modpackId),
  });
  const refresh = () => client.invalidateQueries({ queryKey: ["modpacks"] });
  const rate = useMutation({
    mutationFn: (isPositive: boolean | null) => api.rateModpack(modpackId, isPositive),
    onSuccess: refresh,
  });
  const remove = useMutation({
    mutationFn: () => api.deleteModpack(modpackId),
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: keys.modpacks(gameKey) });
      onClose();
    },
  });
  const install = useMutation({
    mutationFn: () => api.installModpack(gameId, modpackId),
    onSuccess: () => client.invalidateQueries({ queryKey: ["mods"] }),
  });
  if (modpack.isPending) return <Skeleton className="h-60" />;
  if (modpack.isError) {
    return <QueryError error={modpack.error} onRetry={() => void modpack.refetch()} />;
  }
  const { summary, mods, config_files: configFiles } = modpack.data;
  const isMine = summary.is_mine;
  const error = rate.error ?? remove.error ?? install.error;
  return (
    <div className="fade-in flex flex-col gap-4">
      <header className="flex flex-col gap-1">
        <p className="font-semibold text-fg text-lg">{summary.name}</p>
        <p className="text-fg-muted text-sm">
          <PersonLink person={summary.author} />
          {summary.game_version &&
            ` · ${t("modpacks-game-version", { version: summary.game_version })}`}
        </p>
        {summary.description && (
          <p className="whitespace-pre-line text-fg">{summary.description}</p>
        )}
      </header>

      <div className="flex flex-wrap items-center gap-2">
        <Button
          variant="primary"
          icon={Download}
          isLoading={install.isPending}
          onClick={() => install.mutate()}
        >
          {t("modpacks-install")}
        </Button>
        <PressButton
          variant={summary.my_rating === true ? "secondary" : "ghost"}
          icon={ThumbsUp}
          className={cx(summary.my_rating !== true && GHOST_BORDER)}
          isPressed={summary.my_rating === true}
          disabled={rate.isPending}
          onClick={() => rate.mutate(summary.my_rating === true ? null : true)}
        >
          {t("modpacks-rate-up", { count: summary.positive })}
        </PressButton>
        <PressButton
          variant={summary.my_rating === false ? "secondary" : "ghost"}
          icon={ThumbsDown}
          className={cx(summary.my_rating !== false && GHOST_BORDER)}
          isPressed={summary.my_rating === false}
          disabled={rate.isPending}
          onClick={() => rate.mutate(summary.my_rating === false ? null : false)}
        >
          {t("modpacks-rate-down", { count: summary.negative })}
        </PressButton>
        {isMine && (
          <Button
            variant="danger"
            icon={Trash2}
            isLoading={remove.isPending}
            onClick={() => remove.mutate()}
          >
            {t("modpacks-delete")}
          </Button>
        )}
      </div>
      <p className="text-fg-muted text-sm">{t("modpacks-install-hint")}</p>
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}
      {install.data && <InstallReport report={install.data} />}

      <section aria-labelledby="modpack-mods-heading" className="flex flex-col gap-2">
        <h3 id="modpack-mods-heading" className="font-semibold text-fg">
          {t("modpacks-mods", { count: mods.length })}
        </h3>
        <ol className="flex flex-col divide-y divide-border rounded-md border border-border">
          {mods.map((mod, index) => (
            <li
              key={`${mod.source}-${mod.mod_id}`}
              className={cx(
                "flex flex-wrap items-center gap-2 p-2",
                !mod.is_enabled && "text-fg-muted",
              )}
            >
              <span className="w-8 text-fg-subtle text-sm tabular-nums">{index + 1}</span>
              <span className="min-w-0 flex-1">{mod.name}</span>
              {mod.version && <span className="text-fg-subtle text-sm">{mod.version}</span>}
              <Badge>{mod.source === "modio" ? "mod.io" : "Nexus Mods"}</Badge>
              {!mod.is_enabled && <Badge>{t("modpacks-mod-off")}</Badge>}
            </li>
          ))}
        </ol>
        {configFiles.length > 0 && (
          <ul className="flex flex-col gap-1">
            {configFiles.map((file) => (
              <li key={file.path} className="flex items-center gap-2 text-fg-muted text-sm">
                <FileText aria-hidden size={14} />
                {file.path}
              </li>
            ))}
          </ul>
        )}
      </section>

      <section aria-labelledby="modpack-comments-heading" className="flex flex-col gap-2">
        <h3 id="modpack-comments-heading" className="font-semibold text-fg">
          {t("modpacks-comments", { count: summary.comment_count })}
        </h3>
        <CommentThread
          source={{
            queryKey: keys.modpackComments(modpackId),
            invalidateKey: ["modpacks"],
            load: () => api.getModpackComments(modpackId),
            add: (body) => api.addModpackComment(modpackId, body),
            remove: (commentId) => api.deleteModpackComment(commentId),
          }}
        />
      </section>
    </div>
  );
}

function InstallReport({ report }: { report: ModpackInstall }) {
  const { t } = useI18n();
  return (
    <div className="flex flex-col gap-2 rounded-md border border-border p-3" role="status">
      <p className="flex items-center gap-2 text-fg">
        <CircleCheck aria-hidden size={16} className="text-success" />
        {t("modpacks-installed", { count: report.installed, profile: report.profile_name })}
      </p>
      {report.to_open.length > 0 && (
        <>
          <p className="text-fg-muted text-sm">{t("modpacks-to-open-hint")}</p>
          <ul className="flex flex-col gap-1">
            {report.to_open.map((mod) => (
              <li key={mod.url} className="flex items-center gap-2">
                <span className="min-w-0 flex-1">{mod.name}</span>
                <Button
                  variant="ghost"
                  size="sm"
                  icon={ExternalLink}
                  onClick={() => void openUrl(mod.url)}
                >
                  {t("modpacks-open-nexus")}
                </Button>
              </li>
            ))}
          </ul>
        </>
      )}
      {report.failed.map((mod) => (
        <p key={mod.name} className="flex items-center gap-2 text-danger text-sm">
          <CircleAlert aria-hidden size={14} />
          {t("modpacks-failed", { name: mod.name, reason: mod.reason })}
        </p>
      ))}
    </div>
  );
}

function ShareDialog({
  gameId,
  gameKey,
  mine,
  isOpen,
  onClose,
}: {
  gameId: string;
  gameKey: string;
  mine: ModpackSummary[];
  isOpen: boolean;
  onClose: () => void;
}) {
  const { t } = useI18n();
  return (
    <Dialog
      isOpen={isOpen}
      title={t("modpacks-share-title")}
      closeLabel={t("action-close")}
      onClose={onClose}
      size="lg"
    >
      {isOpen && <ShareForm gameId={gameId} gameKey={gameKey} mine={mine} onClose={onClose} />}
    </Dialog>
  );
}

function ShareForm({
  gameId,
  gameKey,
  mine,
  onClose,
}: {
  gameId: string;
  gameKey: string;
  mine: ModpackSummary[];
  onClose: () => void;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [configPaths, setConfigPaths] = useState<string[]>([]);
  const [replaces, setReplaces] = useState(NEW_MODPACK);
  const draft = useQuery({
    queryKey: keys.modpackDraft(gameId),
    queryFn: () => api.getModpackDraft(gameId),
  });
  const share = useMutation({
    mutationFn: () =>
      api.publishModpack(gameId, {
        name,
        description,
        config_paths: configPaths,
        replaces: replaces === NEW_MODPACK ? null : Number(replaces),
      }),
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: keys.modpacks(gameKey) });
      onClose();
    },
  });
  const pickConfigFiles = async () => {
    const picked = await open({
      multiple: true,
      title: t("modpacks-pick-config"),
      defaultPath: draft.data?.game_folder ?? undefined,
    });
    if (!Array.isArray(picked)) return;
    setConfigPaths((current) => [...new Set([...current, ...picked])].slice(0, MAX_CONFIG_FILES));
  };
  if (draft.isPending) return <Skeleton className="h-40" />;
  if (draft.isError) return <QueryError error={draft.error} onRetry={() => void draft.refetch()} />;
  if (draft.data.mods.length === 0) {
    return (
      <EmptyState
        icon={Layers}
        title={t("modpacks-nothing-to-share")}
        description={t("modpacks-nothing-to-share-hint")}
      />
    );
  }
  return (
    <form
      className="fade-in flex flex-col gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        if (name.trim()) share.mutate();
      }}
    >
      <p className="text-fg-muted">{t("modpacks-share-hint", { count: draft.data.mods.length })}</p>
      {draft.data.left_out.length > 0 && (
        <p className="flex items-start gap-2 text-fg-muted text-sm">
          <CircleAlert aria-hidden size={14} className="mt-1 text-warning" />
          {t("modpacks-left-out", { names: draft.data.left_out.join(", ") })}
        </p>
      )}
      {mine.length > 0 && (
        <Field label={t("modpacks-replaces")}>
          {(id) => (
            <Select
              id={id}
              value={replaces}
              onChange={setReplaces}
              options={[
                { value: NEW_MODPACK, label: t("modpacks-new") },
                ...mine.map((modpack) => ({ value: String(modpack.id), label: modpack.name })),
              ]}
            />
          )}
        </Field>
      )}
      <Field label={t("modpacks-name")}>
        {(id) => (
          <Input
            id={id}
            value={name}
            maxLength={MAX_NAME_CHARACTERS}
            onChange={(event) => setName(event.target.value)}
          />
        )}
      </Field>
      <Field label={t("modpacks-description")}>
        {(id) => (
          <Textarea
            id={id}
            rows={4}
            value={description}
            maxLength={MAX_DESCRIPTION_CHARACTERS}
            onChange={(event) => setDescription(event.target.value)}
          />
        )}
      </Field>
      <div className="flex flex-col gap-2">
        <p className="font-semibold">{t("modpacks-config-files")}</p>
        <p className="text-fg-muted text-sm">{t("modpacks-config-files-hint")}</p>
        {configPaths.length > 0 && (
          <ul ref={glideList} className="fade-in flex flex-col gap-1">
            {configPaths.map((path) => (
              <li key={path} className="flex items-center gap-2 text-sm">
                <FileText aria-hidden size={14} />
                <span className="min-w-0 flex-1 truncate">{path}</span>
                <IconButton
                  icon={X}
                  size="sm"
                  label={t("modpacks-remove-config")}
                  onClick={() =>
                    setConfigPaths((current) => current.filter((item) => item !== path))
                  }
                />
              </li>
            ))}
          </ul>
        )}
        <div>
          <Button
            type="button"
            variant="ghost"
            icon={FileText}
            disabled={!draft.data.game_folder}
            onClick={() => void pickConfigFiles()}
          >
            {t("modpacks-add-config")}
          </Button>
        </div>
      </div>
      {share.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, share.error)}
        </p>
      )}
      <div className="flex justify-end">
        <Button type="submit" icon={Share2} isLoading={share.isPending} disabled={!name.trim()}>
          {t("modpacks-publish")}
        </Button>
      </div>
    </form>
  );
}
