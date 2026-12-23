import type { ModioMod } from "@patina/bindings/ModioMod";
import { Badge, Button, Dialog, EmptyState, Input, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleCheck, Download, ExternalLink, KeyRound, PackageSearch, Search } from "lucide-react";
import { useState } from "react";
import { useNavigate } from "react-router";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes } from "../lib/format";
import { api } from "../lib/ipc";
import { keys, SHORT_LIVED_MS } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

/** Finding and installing a game's mods from mod.io, with the person's own API key. */
export function ModioBrowser({
  gameId,
  isOpen,
  onClose,
}: {
  gameId: string;
  isOpen: boolean;
  onClose: () => void;
}) {
  const { t } = useI18n();
  return (
    <Dialog
      isOpen={isOpen}
      title={t("modio-title")}
      closeLabel={t("action-close")}
      onClose={onClose}
      size="lg"
    >
      {isOpen && <ModioPanel gameId={gameId} onClose={onClose} />}
    </Dialog>
  );
}

function ModioPanel({ gameId, onClose }: { gameId: string; onClose: () => void }) {
  const { t } = useI18n();
  const navigate = useNavigate();
  const client = useQueryClient();
  const status = useQuery({
    queryKey: keys.modioStatus(gameId),
    queryFn: () => api.getModioStatus(gameId),
  });
  const link = useMutation({
    mutationFn: (modioGameId: number) => api.linkModioGame(gameId, modioGameId),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.modioStatus(gameId) }),
  });
  if (status.isPending) return <Skeleton className="h-40" />;
  if (status.isLoadingError)
    return <QueryError error={status.error} onRetry={() => void status.refetch()} />;
  if (!status.data.has_key) {
    return (
      <EmptyState
        icon={KeyRound}
        title={t("modio-no-key")}
        description={t("modio-no-key-hint")}
        action={
          <Button
            onClick={() => {
              onClose();
              void navigate("/settings?tab=metadata");
            }}
          >
            {t("modio-open-settings")}
          </Button>
        }
      />
    );
  }
  if (status.data.game === null) {
    if (status.data.candidates.length === 0) {
      return (
        <EmptyState
          icon={PackageSearch}
          title={t("modio-no-game")}
          description={t("modio-no-game-hint")}
        />
      );
    }
    return (
      <div key="pick" className="fade-in flex flex-col gap-3">
        <p className="text-fg-muted">{t("modio-pick-game")}</p>
        <ul className="flex flex-col gap-2">
          {status.data.candidates.map((candidate) => (
            <li key={candidate.id}>
              <Button
                variant="secondary"
                disabled={link.isPending}
                onClick={() => link.mutate(candidate.id)}
                className="w-full justify-start"
              >
                {candidate.name}
              </Button>
            </li>
          ))}
        </ul>
        {link.isError && (
          <p role="alert" className="text-danger">
            {describeError(t, link.error)}
          </p>
        )}
      </div>
    );
  }
  return <ModSearch gameId={gameId} gameName={status.data.game.name} />;
}

function ModSearch({ gameId, gameName }: { gameId: string; gameName: string }) {
  const { t } = useI18n();
  const [draft, setDraft] = useState("");
  const [query, setQuery] = useState("");
  const results = useQuery({
    queryKey: keys.modioMods(gameId, query),
    queryFn: () => api.searchModioMods(gameId, query),
    gcTime: SHORT_LIVED_MS,
  });
  return (
    <div className="fade-in flex flex-col gap-4">
      <form
        className="flex gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          setQuery(draft.trim());
        }}
      >
        <Input
          aria-label={t("modio-search", { game: gameName })}
          placeholder={t("modio-search", { game: gameName })}
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          className="flex-1"
        />
        <Button type="submit" variant="secondary" icon={Search}>
          {t("modio-search-action")}
        </Button>
      </form>
      {results.isPending && <Skeleton className="h-64" />}
      {results.isLoadingError && (
        <QueryError error={results.error} onRetry={() => void results.refetch()} />
      )}
      {results.data?.length === 0 && (
        <EmptyState icon={PackageSearch} title={t("modio-no-results")} />
      )}
      {results.data && results.data.length > 0 && (
        <ul className="fade-in flex max-h-[28rem] flex-col divide-y divide-border overflow-y-auto">
          {results.data.map((found) => (
            <ModioRow key={found.id} gameId={gameId} found={found} />
          ))}
        </ul>
      )}
    </div>
  );
}

function ModioRow({ gameId, found }: { gameId: string; found: ModioMod }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const install = useMutation({
    mutationFn: () => api.installModioMod(gameId, found.id),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.gameMods(gameId) }),
  });
  const details = [
    found.version,
    found.size_bytes === null ? null : formatBytes(locale, found.size_bytes),
    t("modio-downloads", { count: found.downloads_total }),
  ].filter(Boolean);
  return (
    <li className="flex items-start gap-3 py-3">
      <div className="min-w-0 flex-1">
        <p className="flex items-center gap-2 font-semibold text-fg">
          {found.name}
          {found.is_installed && !found.has_update && (
            <Badge tone="success" icon={CircleCheck} className="land-in">
              {t("modio-installed")}
            </Badge>
          )}
        </p>
        <p className="line-clamp-2 text-fg-muted">{found.summary}</p>
        <p className="text-fg-muted text-sm tabular-nums">{details.join(" · ")}</p>
        {install.isError && (
          <p role="alert" className="text-danger">
            {describeError(t, install.error)}
          </p>
        )}
      </div>
      <Button
        variant="ghost"
        icon={ExternalLink}
        onClick={() => void api.openLink(found.profile_url)}
        aria-label={t("modio-open-page", { name: found.name })}
      >
        {t("modio-page")}
      </Button>
      {(!found.is_installed || found.has_update) && (
        <Button
          variant="primary"
          icon={Download}
          isLoading={install.isPending}
          disabled={install.isSuccess}
          onClick={() => install.mutate()}
        >
          {found.has_update ? t("modio-update") : t("modio-install")}
        </Button>
      )}
    </li>
  );
}
