import type { MoveSuggestion } from "@patina/bindings/MoveSuggestion";
import { Button, EmptyState, glideList, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderInput, HardDrive } from "lucide-react";
import { Link } from "react-router";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes, formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

function SuggestionRow({ suggestion }: { suggestion: MoveSuggestion }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const move = useMutation({
    mutationFn: () => api.moveGame(suggestion.game_id, suggestion.library_folder_id),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: keys.folders });
      void client.invalidateQueries({ queryKey: keys.movableGame(suggestion.game_id) });
      // Busy until the list is up to date and the row leaves.
      return client.invalidateQueries({ queryKey: keys.moveSuggestions });
    },
  });
  const played =
    suggestion.last_played_at === null
      ? t("storage-never-played")
      : t("storage-last-played", {
          when: formatRelativeTime(locale, suggestion.last_played_at),
        });
  return (
    <li className="flex flex-col gap-2 p-3">
      <div className="flex flex-wrap items-center gap-3">
        <div className="min-w-0 flex-1">
          <Link
            to={`/game/${suggestion.game_id}`}
            className="text-fg outline-none hover:underline focus-visible:ring-2 focus-visible:ring-focus"
          >
            {suggestion.title}
          </Link>
          <p className="text-fg-muted text-sm">
            {t(`storage-reason-${suggestion.reason}`)}
            {". "}
            {played}
            {". "}
            <span className="tabular-nums">{formatBytes(locale, suggestion.size_bytes)}</span>
          </p>
          <p className="break-all font-mono text-fg-muted text-xs">
            {t("storage-to", { path: suggestion.library_folder })}
          </p>
        </div>
        <Button
          variant="secondary"
          size="sm"
          icon={FolderInput}
          isLoading={move.isPending}
          onClick={() => move.mutate()}
        >
          {t("storage-move")}
        </Button>
      </div>
      {move.isError && (
        <p role="alert" className="reveal-in text-danger text-sm">
          {describeError(t, move.error)}
        </p>
      )}
    </li>
  );
}

/** Hot and cold drives: games played lately belong on the fast drive, idle ones on the slow one. */
export function MoveSuggestions() {
  const { t } = useI18n();
  const suggestions = useQuery({ queryKey: keys.moveSuggestions, queryFn: api.getMoveSuggestions });
  return (
    <section aria-labelledby="move-suggestions-heading" className="flex flex-col gap-3">
      <h3 id="move-suggestions-heading" className="font-semibold text-fg">
        {t("storage-suggestions-heading")}
      </h3>
      <p className="text-fg-muted text-sm">{t("storage-suggestions-description")}</p>
      {suggestions.isPending && <Skeleton className="h-16" />}
      {suggestions.isLoadingError && (
        <QueryError error={suggestions.error} onRetry={() => void suggestions.refetch()} />
      )}
      {suggestions.data !== undefined && suggestions.data.length === 0 && (
        <EmptyState
          icon={HardDrive}
          title={t("storage-suggestions-empty")}
          description={t("storage-suggestions-empty-description")}
        />
      )}
      {suggestions.data !== undefined && suggestions.data.length > 0 && (
        <ul
          ref={glideList}
          className="list-in relative divide-y divide-border rounded-md border border-border"
        >
          {suggestions.data.map((suggestion) => (
            <SuggestionRow key={suggestion.game_id} suggestion={suggestion} />
          ))}
        </ul>
      )}
    </section>
  );
}
