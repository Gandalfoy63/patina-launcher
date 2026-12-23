import type { LaunchScript } from "@patina/bindings/LaunchScript";
import type { LaunchScripts as Scripts } from "@patina/bindings/LaunchScripts";
import { Button, Field, IconButton, Input, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, Save, X } from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { argumentsText, parseArguments } from "../screens/LaunchOptionsForm";
import { describeError, QueryError } from "./ErrorMessage";

type Draft = { program: string; arguments: string };

function toDraft(script: LaunchScript | null): Draft {
  return { program: script?.program ?? "", arguments: argumentsText(script?.arguments ?? []) };
}

function fromDraft(draft: Draft): LaunchScript | null {
  const program = draft.program.trim();
  return program ? { program, arguments: parseArguments(draft.arguments) } : null;
}

/** Programs run before the game starts and after it stops. Local only. */
export function LaunchScripts({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const scripts = useQuery({
    queryKey: keys.launchScripts(gameId),
    queryFn: () => api.getLaunchScripts(gameId),
  });
  return (
    <section aria-labelledby="launch-scripts-heading" className="flex max-w-xl flex-col gap-3">
      <div>
        <h3 id="launch-scripts-heading" className="font-semibold text-fg">
          {t("launch-scripts")}
        </h3>
        <p className="text-fg-muted text-sm">{t("launch-scripts-help")}</p>
      </div>
      {scripts.isPending ? (
        <Skeleton className="h-40" />
      ) : scripts.isLoadingError ? (
        <QueryError error={scripts.error} onRetry={() => void scripts.refetch()} />
      ) : (
        <ScriptsForm gameId={gameId} scripts={scripts.data} />
      )}
    </section>
  );
}

function ScriptsForm({ gameId, scripts }: { gameId: string; scripts: Scripts }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [before, setBefore] = useState(toDraft(scripts.before));
  const [after, setAfter] = useState(toDraft(scripts.after));
  const save = useMutation({
    mutationFn: () =>
      api.saveLaunchScripts(gameId, { before: fromDraft(before), after: fromDraft(after) }),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.launchScripts(gameId) }),
  });
  return (
    <form
      className="fade-in flex flex-col gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        save.mutate();
      }}
    >
      <ScriptFields
        label={t("launch-script-before")}
        description={t("launch-script-before-help")}
        draft={before}
        onChange={setBefore}
      />
      <ScriptFields
        label={t("launch-script-after")}
        description={t("launch-script-after-help")}
        draft={after}
        onChange={setAfter}
      />
      {save.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, save.error)}
        </p>
      )}
      {save.isSuccess && (
        <p className="reveal-in text-fg-muted text-sm">{t("launch-scripts-saved")}</p>
      )}
      <div>
        <Button type="submit" icon={Save} isLoading={save.isPending}>
          {t("action-save")}
        </Button>
      </div>
    </form>
  );
}

function ScriptFields({
  label,
  description,
  draft,
  onChange,
}: {
  label: string;
  description: string;
  draft: Draft;
  onChange: (draft: Draft) => void;
}) {
  const { t } = useI18n();
  const pick = async () => {
    const picked = await open({ multiple: false, title: t("launch-script-pick") });
    if (typeof picked === "string") onChange({ ...draft, program: picked });
  };
  return (
    <fieldset className="flex flex-col gap-2 rounded-md border border-border p-3">
      <legend className="px-1 text-fg">{label}</legend>
      <p className="text-fg-muted text-sm">{description}</p>
      <Field label={t("launch-script-program")}>
        {(id) => (
          <div className="flex gap-2">
            <Input
              id={id}
              className="flex-1"
              value={draft.program}
              placeholder={t("launch-script-none")}
              onChange={(event) => onChange({ ...draft, program: event.target.value })}
            />
            <IconButton
              icon={FolderOpen}
              label={t("launch-script-pick")}
              onClick={() => void pick()}
            />
            {draft.program && (
              <IconButton
                icon={X}
                label={t("launch-script-clear")}
                onClick={() => onChange({ program: "", arguments: "" })}
              />
            )}
          </div>
        )}
      </Field>
      {draft.program && (
        <Field
          label={t("launch-arguments")}
          description={t("launch-arguments-help")}
          className="reveal-in"
        >
          {(id) => (
            <Input
              id={id}
              value={draft.arguments}
              onChange={(event) => onChange({ ...draft, arguments: event.target.value })}
            />
          )}
        </Field>
      )}
    </fieldset>
  );
}
