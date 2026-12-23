import type { Person } from "@patina/bindings/Person";
import { Button, EmptyState, glideSections, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, EyeOff, ImageUp, SearchX, Trash2 } from "lucide-react";
import { useRef } from "react";
import { useNavigate, useParams } from "react-router";
import { Avatar } from "../components/Avatar";
import { ChallengeList } from "../components/Challenges";
import { describeError, QueryError } from "../components/ErrorMessage";
import { FriendActions, PresenceDot, presenceText } from "../components/People";
import { BadgeShelf, GoalList, LevelBar } from "../components/Progression";
import { useChangeMotion } from "../components/useChangeMotion";
import { useI18n } from "../i18n/I18nProvider";
import { formatDate, formatPlaytime, formatRelativeTime } from "../lib/format";
import { api, PatinaError } from "../lib/ipc";
import { toAvatar } from "../lib/pictureFile";
import { levelStartXp } from "../lib/progression";
import { keys } from "../lib/queries";

const RETRO_FRESH_MS = 5 * 60_000;
const SHOWN_UNLOCKS = 10;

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
  const isMe = person.friendship === "me";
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
        <div className="flex items-start gap-6">
          <Avatar person={person} size="lg" />
          <div className="flex min-w-0 flex-col gap-2">
            <h1 className="truncate font-semibold text-3xl text-fg">{person.display_name}</h1>
            <p className="flex items-center gap-2 text-fg-muted">
              <PresenceDot presence={person.presence} />
              <span ref={presenceRef}>{presence}</span>
            </p>
            {person.status_message && <p className="text-fg">{person.status_message}</p>}
            <p className="text-fg-subtle text-sm">
              {t("person-member-since", { date: formatDate(locale, member_since) })}
            </p>
            {isMe ? <PictureActions person={person} /> : <FriendActions person={person} />}
          </div>
        </div>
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
      {stats && <RetroSection personId={person.id} />}
      {isMe && <ChallengeList />}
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

/** Changes or removes the viewer's own picture. */
function PictureActions({ person }: { person: Person }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const input = useRef<HTMLInputElement>(null);
  const refresh = () => client.invalidateQueries({ queryKey: ["social"] });
  const change = useMutation({
    mutationFn: async (file: File) => {
      const picture = await toAvatar(file).catch(() => null);
      if (!picture) return "unreadable" as const;
      await api.setAvatar(picture);
      return "saved" as const;
    },
    onSuccess: refresh,
  });
  const remove = useMutation({ mutationFn: api.removeAvatar, onSuccess: refresh });
  const error = change.error ?? remove.error;
  return (
    <div className="flex flex-wrap items-center gap-2">
      <input
        ref={input}
        type="file"
        accept="image/png,image/jpeg,image/webp"
        className="hidden"
        onChange={(event) => {
          const file = event.target.files?.[0];
          // The same file can be picked again.
          event.target.value = "";
          if (file) change.mutate(file);
        }}
      />
      <Button
        size="sm"
        variant="secondary"
        icon={ImageUp}
        isLoading={change.isPending}
        onClick={() => input.current?.click()}
      >
        {person.avatar_changed_at === null ? t("person-add-picture") : t("person-change-picture")}
      </Button>
      {person.avatar_changed_at !== null && (
        <Button
          size="sm"
          variant="ghost"
          icon={Trash2}
          isLoading={remove.isPending}
          onClick={() => remove.mutate()}
        >
          {t("person-remove-picture")}
        </Button>
      )}
      {(error || change.data === "unreadable") && (
        <span role="alert" className="reveal-in text-danger text-sm">
          {error ? describeError(t, error) : t("person-picture-unreadable")}
        </span>
      )}
    </div>
  );
}

/** What the Depot reads on RetroAchievements for someone who gave their username. */
function RetroSection({ personId }: { personId: number }) {
  const { locale, t } = useI18n();
  const retro = useQuery({
    queryKey: keys.retroProfile(personId),
    queryFn: () => api.getRetroProfile(personId),
    staleTime: RETRO_FRESH_MS,
  });
  if (retro.isPending || retro.data === null) return null;
  return (
    <section aria-labelledby="person-retro" className="fade-in flex flex-col gap-4">
      <h2 id="person-retro" className="font-semibold text-fg text-lg">
        RetroAchievements
      </h2>
      {retro.isLoadingError && (
        <QueryError error={retro.error} onRetry={() => void retro.refetch()} />
      )}
      {retro.data && (
        <>
          <p className="text-fg-muted">
            {t("person-retro-points", { name: retro.data.user, points: retro.data.points })}
          </p>
          {retro.data.recent.length === 0 ? (
            <p className="text-fg-muted">{t("person-retro-none")}</p>
          ) : (
            <ul className="flex flex-col divide-y divide-border rounded-md border border-border">
              {retro.data.recent.slice(0, SHOWN_UNLOCKS).map((unlock) => (
                <li
                  key={`${unlock.unlocked_at} ${unlock.game_title} ${unlock.title}`}
                  className="flex items-center justify-between gap-4 px-4 py-3"
                >
                  <span className="min-w-0">
                    <span className="block truncate text-fg">{unlock.title}</span>
                    <span className="block truncate text-fg-muted text-sm">
                      {unlock.game_title} · {unlock.console}
                    </span>
                  </span>
                  <span className="shrink-0 text-right text-fg-muted text-sm tabular-nums">
                    {t("person-retro-unlock-points", { points: unlock.points })}
                    <span className="block text-fg-subtle">
                      {formatRelativeTime(locale, unlockSeconds(unlock.unlocked_at))}
                    </span>
                  </span>
                </li>
              ))}
            </ul>
          )}
        </>
      )}
    </section>
  );
}

/** RetroAchievements writes UTC as `2026-12-23 14:05:00`. */
function unlockSeconds(unlockedAt: string): number {
  return Math.floor(Date.parse(`${unlockedAt.replace(" ", "T")}Z`) / 1000);
}
