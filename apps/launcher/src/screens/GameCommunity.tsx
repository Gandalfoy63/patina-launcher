import type { CommunityLinkKind } from "@patina/bindings/CommunityLinkKind";
import type { CompatRating } from "@patina/bindings/CompatRating";
import type { CompatReport } from "@patina/bindings/CompatReport";
import type { GameSummary } from "@patina/bindings/GameSummary";
import { Badge, type BadgeTone, Button, Field, Select, Skeleton, Textarea } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  CircleAlert,
  CircleCheck,
  CircleX,
  ExternalLink,
  type LucideIcon,
  Newspaper,
  Save,
  Trash2,
  Wrench,
} from "lucide-react";
import { useEffect, useState } from "react";
import { describeError, QueryError } from "../components/ErrorMessage";
import { useI18n } from "../i18n/I18nProvider";
import { formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";

const RATINGS: CompatRating[] = ["perfect", "playable", "in_game", "menus", "broken"];
const MAX_NOTE_CHARACTERS = 500;
const RATING_LOOK: Record<CompatRating, { tone: BadgeTone; icon: LucideIcon }> = {
  perfect: { tone: "success", icon: CircleCheck },
  playable: { tone: "success", icon: CircleCheck },
  in_game: { tone: "warning", icon: CircleAlert },
  menus: { tone: "danger", icon: CircleX },
  broken: { tone: "danger", icon: CircleX },
};
/** PCSX2's scale from 1 to 6, in Patina's words. */
const PCSX2_RATINGS: Record<number, CompatRating> = {
  1: "broken",
  2: "menus",
  3: "menus",
  4: "in_game",
  5: "playable",
  6: "perfect",
};

function RatingBadge({ rating }: { rating: CompatRating }) {
  const { t } = useI18n();
  const look = RATING_LOOK[rating];
  return (
    <Badge tone={look.tone} icon={look.icon}>
      {t(`compat-${rating}`)}
    </Badge>
  );
}

/** Links, Steam news and patch notes. */
export function GameCommunity({ game }: { game: GameSummary }) {
  const { locale, t } = useI18n();
  const community = useQuery({
    queryKey: keys.community(game.id),
    queryFn: () => api.getGameCommunity(game.id),
  });
  if (community.isPending) return <Skeleton className="h-32" />;
  if (community.isLoadingError) {
    return <QueryError error={community.error} onRetry={() => void community.refetch()} />;
  }
  const { links, news, is_news_unavailable } = community.data;
  return (
    <div className="flex flex-col gap-6">
      <ul className="flex flex-wrap gap-2" aria-label={t("community-links")}>
        {links.map((link) => (
          <li key={link.kind}>
            <Button
              variant="secondary"
              icon={ExternalLink}
              onClick={() => void api.openLink(link.url)}
            >
              {t(`community-link-${link.kind satisfies CommunityLinkKind}`)}
            </Button>
          </li>
        ))}
      </ul>
      {is_news_unavailable && (
        <p className="flex items-center gap-2 text-fg-muted">
          <CircleAlert aria-hidden size={16} className="text-warning" />
          {t("community-news-unavailable")}
        </p>
      )}
      {news.length > 0 && (
        <section aria-labelledby="news-heading" className="flex flex-col gap-2">
          <h3 id="news-heading" className="font-semibold text-fg">
            {t("community-news")}
          </h3>
          <ul className="flex flex-col gap-1">
            {news.map((item) => (
              <li key={item.url}>
                <button
                  type="button"
                  className="flex w-full items-start gap-3 rounded-md px-3 py-2 text-left hover:bg-surface-hover"
                  onClick={() => void api.openLink(item.url)}
                >
                  {item.is_patch_notes ? (
                    <Wrench aria-hidden size={16} className="mt-0.5 shrink-0 text-fg-subtle" />
                  ) : (
                    <Newspaper aria-hidden size={16} className="mt-0.5 shrink-0 text-fg-subtle" />
                  )}
                  <span className="min-w-0 flex-1">
                    <span className="block text-fg">{item.title}</span>
                    <span className="block text-fg-subtle text-sm">
                      {item.is_patch_notes ? t("community-patch-notes") : item.source}
                      {" · "}
                      {formatRelativeTime(locale, item.published_at)}
                    </span>
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}

function MyReport({
  gameId,
  emulatorId,
  mine,
}: {
  gameId: string;
  emulatorId: string;
  mine: CompatReport | undefined;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [rating, setRating] = useState<CompatRating>(mine?.rating ?? "playable");
  const [note, setNote] = useState(mine?.note ?? "");
  useEffect(() => {
    setRating(mine?.rating ?? "playable");
    setNote(mine?.note ?? "");
  }, [mine]);
  const refresh = () => void client.invalidateQueries({ queryKey: keys.compatibility(gameId) });
  const save = useMutation({
    mutationFn: () => api.saveCompatReport(gameId, rating, note),
    onSettled: refresh,
  });
  const remove = useMutation({
    mutationFn: () => api.deleteCompatReport(gameId, emulatorId),
    onSettled: refresh,
  });
  const error = save.error ?? remove.error;
  return (
    <div className="flex flex-col gap-3 rounded-lg border border-border bg-surface p-4">
      <h4 className="font-semibold text-fg">{t("compat-my-report", { emulator: emulatorId })}</h4>
      <Field label={t("compat-rating")}>
        {(id) => (
          <Select
            id={id}
            value={rating}
            onChange={(value) => setRating(value as CompatRating)}
            options={RATINGS.map((value) => ({ value, label: t(`compat-${value}`) }))}
          />
        )}
      </Field>
      <Field label={t("compat-note")}>
        {(id) => (
          <Textarea
            id={id}
            value={note}
            maxLength={MAX_NOTE_CHARACTERS}
            placeholder={t("compat-note-hint")}
            onChange={(event) => setNote(event.target.value)}
          />
        )}
      </Field>
      <div className="flex gap-2">
        <Button
          variant="secondary"
          icon={Save}
          isLoading={save.isPending}
          onClick={() => save.mutate()}
        >
          {mine ? t("action-update-report") : t("action-share-report")}
        </Button>
        {mine && (
          <Button
            variant="ghost"
            icon={Trash2}
            isLoading={remove.isPending}
            onClick={() => remove.mutate()}
          >
            {t("action-delete")}
          </Button>
        )}
      </div>
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}
    </div>
  );
}

/** PCSX2's public rating and reports from people on the Depot. */
export function GameCompatibility({ game }: { game: GameSummary }) {
  const { locale, t } = useI18n();
  const compatibility = useQuery({
    queryKey: keys.compatibility(game.id),
    queryFn: () => api.getGameCompatibility(game.id),
  });
  if (compatibility.isPending) return <Skeleton className="h-24" />;
  if (compatibility.isLoadingError) {
    return <QueryError error={compatibility.error} onRetry={() => void compatibility.refetch()} />;
  }
  const { emulator_id, pcsx2_rating, depot, is_depot_unavailable } = compatibility.data;
  const pcsx2 = pcsx2_rating === null ? undefined : PCSX2_RATINGS[pcsx2_rating];
  const mine = depot?.mine.find((report) => report.emulator_id === emulator_id);
  const hasNothing = !pcsx2 && !depot && !is_depot_unavailable;
  return (
    <div className="flex flex-col gap-4">
      {hasNothing && <p className="text-fg-muted">{t("compat-none")}</p>}
      {pcsx2 && (
        <p className="flex flex-wrap items-center gap-2 text-fg">
          {t("compat-pcsx2-list")}
          <RatingBadge rating={pcsx2} />
        </p>
      )}
      {is_depot_unavailable && (
        <p className="flex items-center gap-2 text-fg-muted">
          <CircleAlert aria-hidden size={16} className="text-warning" />
          {t("compat-depot-unavailable")}
        </p>
      )}
      {depot && depot.reports.length === 0 && (
        <p className="text-fg-muted">{t("compat-no-reports")}</p>
      )}
      {depot && depot.reports.length > 0 && (
        <ul className="flex flex-col gap-3">
          {depot.reports.map((report) => (
            <li
              key={`${report.author.id}-${report.emulator_id}`}
              className="flex flex-col gap-1 border-border border-b pb-3 last:border-b-0"
            >
              <span className="flex flex-wrap items-center gap-2">
                <RatingBadge rating={report.rating} />
                <span className="text-fg">{report.author.display_name}</span>
                <span className="text-fg-subtle text-sm">
                  {report.emulator_id} · {formatRelativeTime(locale, report.updated_at)}
                </span>
              </span>
              {report.note && <p className="whitespace-pre-line text-fg-muted">{report.note}</p>}
            </li>
          ))}
        </ul>
      )}
      {depot && emulator_id && <MyReport gameId={game.id} emulatorId={emulator_id} mine={mine} />}
    </div>
  );
}
