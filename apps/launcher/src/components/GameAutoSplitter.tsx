import type { AutoSplitterSetting } from "@patina/bindings/AutoSplitterSetting";
import type { AutoSplitterView } from "@patina/bindings/AutoSplitterView";
import type { SettingInput } from "@patina/bindings/SettingInput";
import { Badge, Button, Field, Input, Select, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  CircleAlert,
  CirclePause,
  CirclePlay,
  Cpu,
  FileUp,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { useEffect, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

const AUTO_SPLITTER_EVENT = "auto-splitter";

function StatusBadge({ view }: { view: AutoSplitterView }) {
  const { t } = useI18n();
  if (view.status === "running") {
    return (
      <Badge tone="success" icon={CirclePlay}>
        {t("autosplit-status-running")}
      </Badge>
    );
  }
  if (view.status === "stopped") {
    return (
      <Badge tone="danger" icon={CircleAlert}>
        {t("autosplit-status-stopped")}
      </Badge>
    );
  }
  return (
    <Badge tone="neutral" icon={CirclePause}>
      {t("autosplit-status-idle")}
    </Badge>
  );
}

/** A text setting, saved when it loses focus or on Enter. */
function TextSetting({
  setting,
  value,
  onSave,
}: {
  setting: AutoSplitterSetting;
  value: string;
  onSave: (value: string) => void;
}) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  return (
    <Field label={setting.description} description={setting.tooltip ?? undefined}>
      {(id) => (
        <Input
          id={id}
          value={draft}
          maxLength={1000}
          onChange={(event) => setDraft(event.target.value)}
          onBlur={() => draft !== value && onSave(draft)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && draft !== value) onSave(draft);
          }}
        />
      )}
    </Field>
  );
}

function SettingRow({
  setting,
  onChange,
}: {
  setting: AutoSplitterSetting;
  onChange: (input: SettingInput) => void;
}) {
  const { t } = useI18n();
  const kind = setting.kind;
  switch (kind.kind) {
    case "title":
      return (
        <p className={kind.heading_level === 0 ? "font-semibold text-fg" : "text-fg-muted"}>
          {setting.description}
        </p>
      );
    case "bool":
      return (
        <Switch
          label={setting.description}
          description={setting.tooltip ?? undefined}
          checked={kind.value}
          onChange={(value) => onChange({ kind: "bool", value })}
        />
      );
    case "choice":
      return (
        <Field label={setting.description} description={setting.tooltip ?? undefined}>
          {(id) => (
            <Select
              id={id}
              value={kind.value}
              options={kind.options.map((option) => ({
                value: option.key,
                label: option.description,
              }))}
              onChange={(value) => onChange({ kind: "choice", value })}
            />
          )}
        </Field>
      );
    case "text":
      return (
        <TextSetting
          setting={setting}
          value={kind.value}
          onSave={(value) => onChange({ kind: "text", value })}
        />
      );
    case "file_select":
      return (
        <p className="text-fg-muted">
          {t("autosplit-file-setting", { name: setting.description })}
        </p>
      );
  }
}

/**
 * The game's LiveSplit auto-splitter: picked from a `.wasm` file, run while
 * the game plays with no file or network access, and shown only the
 * processes the person approves beyond the game's own.
 */
export function GameAutoSplitter({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const query = useQuery({
    queryKey: keys.autoSplitter(gameId),
    queryFn: () => api.getAutoSplitter(gameId),
  });
  useEffect(() => {
    const stop = listen<string>(AUTO_SPLITTER_EVENT, (event) => {
      if (event.payload === gameId) {
        void client.invalidateQueries({ queryKey: keys.autoSplitter(gameId) });
      }
    });
    return () => void stop.then((unlisten) => unlisten());
  }, [client, gameId]);
  const saved = (view: AutoSplitterView | null) => {
    if (view) client.setQueryData(keys.autoSplitter(gameId), view);
  };
  const pick = useMutation({
    mutationFn: async () => {
      const path = await open({
        multiple: false,
        title: t("autosplit-pick"),
        filters: [{ name: t("autosplit-files"), extensions: ["wasm"] }],
      });
      if (typeof path !== "string") return null;
      return api.setAutoSplitter(gameId, path);
    },
    onSuccess: saved,
  });
  const remove = useMutation({
    mutationFn: () => api.removeAutoSplitter(gameId),
    onSuccess: saved,
  });
  const change = useMutation({
    mutationFn: ({ key, value }: { key: string; value: SettingInput }) =>
      api.setAutoSplitterSetting(gameId, key, value),
    onSuccess: saved,
  });
  const allow = useMutation({
    mutationFn: ({ name, isAllowed }: { name: string; isAllowed: boolean }) =>
      api.allowAutoSplitterProcess(gameId, name, isAllowed),
    onSuccess: saved,
  });

  if (query.isPending) return <Skeleton className="h-24" />;
  if (query.isLoadingError) {
    return <QueryError error={query.error} onRetry={() => void query.refetch()} />;
  }
  const view = query.data;
  const error = pick.error ?? remove.error ?? change.error ?? allow.error;

  return (
    <section
      aria-labelledby={`autosplit-${gameId}`}
      className="fade-in flex max-w-xl flex-col gap-3"
    >
      <div className="flex flex-wrap items-center gap-2">
        <h3 id={`autosplit-${gameId}`} className="font-semibold text-fg">
          {t("autosplit-title")}
        </h3>
        {view.is_set && <StatusBadge view={view} />}
      </div>
      <p className="text-fg-muted">{t("autosplit-hint")}</p>
      {view.is_set && view.settings.length > 0 && (
        <div className="reveal-in flex flex-col gap-3">
          {view.settings.map((setting) => (
            <SettingRow
              key={setting.key}
              setting={setting}
              onChange={(value) => change.mutate({ key: setting.key, value })}
            />
          ))}
        </div>
      )}
      {view.asked_processes.length > 0 && (
        <fieldset className="reveal-in flex flex-col gap-2" aria-label={t("autosplit-asked")}>
          <p className="text-fg">{t("autosplit-asked-hint")}</p>
          {view.asked_processes.map((name) => (
            <div key={name} className="flex flex-wrap items-center gap-2">
              <Cpu size={16} aria-hidden className="text-fg-muted" />
              <span className="font-semibold text-fg">{name}</span>
              <Button
                variant="secondary"
                size="sm"
                icon={ShieldCheck}
                isLoading={allow.isPending && allow.variables?.name === name}
                onClick={() => allow.mutate({ name, isAllowed: true })}
              >
                {t("autosplit-allow")}
              </Button>
            </div>
          ))}
        </fieldset>
      )}
      {view.allowed_processes.length > 0 && (
        <fieldset className="reveal-in flex flex-col gap-2" aria-label={t("autosplit-allowed")}>
          <p className="text-fg-muted">{t("autosplit-allowed")}</p>
          {view.allowed_processes.map((name) => (
            <div key={name} className="flex flex-wrap items-center gap-2">
              <span className="text-fg">{name}</span>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => allow.mutate({ name, isAllowed: false })}
              >
                {t("autosplit-disallow")}
              </Button>
            </div>
          ))}
        </fieldset>
      )}
      <div className="flex flex-wrap gap-2">
        <Button
          variant="ghost"
          icon={FileUp}
          isLoading={pick.isPending}
          onClick={() => pick.mutate()}
        >
          {view.is_set ? t("autosplit-replace") : t("autosplit-pick")}
        </Button>
        {view.is_set && (
          <Button
            variant="ghost"
            icon={Trash2}
            isLoading={remove.isPending}
            onClick={() => remove.mutate()}
          >
            {t("autosplit-remove")}
          </Button>
        )}
      </div>
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}
    </section>
  );
}
