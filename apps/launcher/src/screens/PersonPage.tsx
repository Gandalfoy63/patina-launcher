import { Button, EmptyState, glideSections, Skeleton } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import { ArrowLeft, EyeOff, SearchX } from "lucide-react";
import { useNavigate, useParams } from "react-router";
import { QueryError } from "../components/ErrorMessage";
import { FriendActions, PresenceDot, presenceText } from "../components/People";
import { BadgeShelf, GoalList, LevelBar } from "../components/Progression";
import { useChangeMotion } from "../components/useChangeMotion";
import { useI18n } from "../i18n/I18nProvider";
import { formatDate, formatPlaytime, formatRelativeTime } from "../lib/format";
import { api, PatinaError } from "../lib/ipc";
import { levelStartXp } from "../lib/progression";
import { keys } from "../lib/queries";

/** Someone's profile on the Depot, with what they keep from the viewer left out by the Depot. */
export function PersonPage() {
  const { userId = "" } = useParams();
  const id = Number(userId);
  const { locale, t } = useI18n();
  const navigate = useNavigate();
  const profile = useQuery({
    queryKey: keys.person(id),
    queryFn: () => api.getPerson(id),
    enabled: Number.isInteger(id),
  });
  const presence = presenceText(t, profile.data?.person.presence ?? null);
  const presenceRef = useChangeMotion<HTMLSpanElement>(presence, "fade");

  if (profile.isPending) {
    return (
      <div className="mx-auto flex max-w-4xl flex-col gap-8 p-8" aria-busy="true">
        <Skeleton className="h-52" />
        <Skeleton className="h-48" />
      </div>
    );
  }
  if (profile.isLoadingError) {
    if (profile.error instanceof PatinaError && profile.error.code === "not_found") {
      return (
        <EmptyState
          className="mt-24"
          icon={SearchX}
          title={t("person-missing")}
          action={
            <Button variant="secondary" icon={ArrowLeft} onClick={() => navigate("/friends")}>
              {t("action-back")}
            </Button>
          }
        />
      );
    }
    return (
      <div className="p-8">
        <QueryError error={profile.error} onRetry={() => void profile.refetch()} />
      </div>
    );
  }
  const { person, bio, stats, member_since, progression } = profile.data;
  return (
    <article ref={glideSections} className="mx-auto flex max-w-4xl flex-col gap-8 p-8">
      <header className="flex flex-col gap-3">
        <Button
          variant="ghost"
          size="sm"
          icon={ArrowLeft}
          className="self-start"
          onClick={() => navigate(-1)}
        >
          {t("action-back")}
        </Button>
        <h1 className="font-semibold text-3xl text-fg">{person.display_name}</h1>
        <p className="flex items-center gap-2 text-fg-muted">
          <PresenceDot presence={person.presence} />
          <span ref={presenceRef}>{presence}</span>
        </p>
        {person.status_message && <p className="text-fg">{person.status_message}</p>}
        <p className="text-fg-subtle text-sm">
          {t("person-member-since", { date: formatDate(locale, member_since) })}
        </p>
        <FriendActions person={person} />
      </header>
      {bio && <p className="whitespace-pre-line text-fg">{bio}</p>}
      {progression && (
        <section aria-labelledby="person-progression" className="flex flex-col gap-4">
          <h2 id="person-progression" className="font-semibold text-fg text-lg">
            {t("progression-title")}
          </h2>
          <LevelBar
            level={progression.level}
            xp={progression.xp}
            start={levelStartXp(progression.level)}
            next={levelStartXp(progression.level + 1)}
          />
          <BadgeShelf badges={progression.badges} />
          {progression.goals.length > 0 && <GoalList goals={progression.goals} />}
        </section>
      )}
      <section aria-labelledby="person-stats" className="flex flex-col gap-4">
        <h2 id="person-stats" className="font-semibold text-fg text-lg">
          {t("person-stats")}
        </h2>
        {stats ? (
          <>
            <dl className="flex gap-10">
              <div>
                <dt className="text-fg-muted text-sm">{t("person-total-playtime")}</dt>
                <dd className="font-semibold text-fg text-xl tabular-nums">
                  {formatPlaytime(locale, Number(stats.total_minutes))}
                </dd>
              </div>
              <div>
                <dt className="text-fg-muted text-sm">{t("person-games-played")}</dt>
                <dd className="font-semibold text-fg text-xl tabular-nums">{stats.games_played}</dd>
              </div>
            </dl>
            {stats.recent.length === 0 ? (
              <p className="text-fg-muted">{t("person-no-recent")}</p>
            ) : (
              <ul className="flex flex-col divide-y divide-border rounded-md border border-border">
                {stats.recent.map((game) => (
                  <li
                    key={game.game_key}
                    className="flex items-center justify-between gap-4 px-4 py-3"
                  >
                    <span className="truncate text-fg">{game.title}</span>
                    <span className="shrink-0 text-fg-muted text-sm tabular-nums">
                      {formatPlaytime(locale, Number(game.minutes))} ·{" "}
                      {formatRelativeTime(locale, Number(game.last_played))}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </>
        ) : (
          <p className="flex items-center gap-2 text-fg-muted">
            <EyeOff aria-hidden size={16} />
            {t("person-stats-hidden")}
          </p>
        )}
      </section>
    </article>
  );
}
