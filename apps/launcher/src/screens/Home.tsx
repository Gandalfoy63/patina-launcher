import type { Activity } from "@patina/bindings/Activity";
import type { GameSummary } from "@patina/bindings/GameSummary";
import type { RecentUnlock } from "@patina/bindings/RecentUnlock";
import { Button, buttonClasses, cx, EmptyState, Skeleton } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import {
  ChartColumn,
  Clock,
  Dices,
  Flame,
  Gamepad2,
  RefreshCw,
  Sparkles,
  Timer,
  Trophy,
  Users,
} from "lucide-react";
import { type ReactNode, useEffect, useMemo, useState } from "react";
import { Link } from "react-router";
import { HomeAccountSetup } from "../components/AccountSetup";
import { QueryError } from "../components/ErrorMessage";
import { headline } from "../components/Feed";
import { GameRow, GameRowSkeleton } from "../components/GameRow";
import { BacklogRouletteDialog, PlayPickerDialog } from "../components/PlayPicker";
import { useI18n, useT } from "../i18n/I18nProvider";
import { hasArt, isSoftware } from "../lib/art";
import { keepArtReady } from "../lib/artMemory";
import { formatPlaytime, formatRelativeTime } from "../lib/format";
import { api, fileUrl } from "../lib/ipc";
import {
  keys,
  libraryStatsQuery,
  useDepotStatus,
  useGame,
  useGames,
  useImportLibrary,
} from "../lib/queries";
import { SHORT_SESSION_MINUTES } from "../lib/sessions";
import { PlayButton } from "./GamePage";
import "../components/home-motion.css";

const ROW_LENGTH = 20;
const SKELETON_ROWS = 3;
const PANEL_ITEMS = 5;

/**
 * Home, like a console's: the game to pick back up, then what happened
 * since (playtime, achievements, friends), then the library rows. Games
 * without artwork stay out: they wait in the library's No artwork folder.
 */
export function Home() {
  const t = useT();
  const games = useGames();
  const scan = useImportLibrary();
  const [openDialog, setOpenDialog] = useState<"picker" | "roulette" | null>(null);

  const rows = useMemo(() => {
    const all = (games.data ?? []).filter(hasArt);
    const played = all
      .filter((game) => game.last_played !== null)
      .sort((left, right) => (right.last_played ?? 0) - (left.last_played ?? 0));
    // The banner wants wide art: the newest installed game that has some.
    const resume =
      played.find(
        (game) => game.is_installed && !isSoftware(game) && (game.hero_path || game.header_path),
      ) ?? null;
    const recentlyAdded = [...all].sort((left, right) => right.added_at - left.added_at);
    const installed = all.filter((game) => game.is_installed);
    const quick = installed.filter(
      (game) =>
        game.average_session_minutes !== null &&
        game.average_session_minutes <= SHORT_SESSION_MINUTES,
    );
    return {
      resume,
      recentlyPlayed: played.filter((game) => game.id !== resume?.id).slice(0, ROW_LENGTH),
      recentlyAdded: recentlyAdded.slice(0, ROW_LENGTH),
      installed: installed.slice(0, ROW_LENGTH),
      quick: quick.slice(0, ROW_LENGTH),
    };
  }, [games.data]);

  if (games.isPending) {
    return (
      <div className="flex flex-col gap-10 p-8" aria-busy="true">
        <Skeleton className="h-80 rounded-lg" />
        <Skeleton className="h-10 w-96" />
        <div className="grid gap-4 lg:grid-cols-3">
          <Skeleton className="h-56 rounded-lg lg:h-80" />
          <Skeleton className="h-56 rounded-lg lg:h-80" />
          <Skeleton className="h-56 rounded-lg lg:h-80" />
        </div>
        {Array.from({ length: SKELETON_ROWS }, (_, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
          <GameRowSkeleton key={index} />
        ))}
      </div>
    );
  }
  if (games.isLoadingError) {
    return (
      <div className="p-8">
        <QueryError error={games.error} onRetry={() => void games.refetch()} />
      </div>
    );
  }
  if (games.data.length === 0) {
    return (
      <EmptyState
        className="mt-24"
        icon={Gamepad2}
        title={t("home-empty-title")}
        description={t("home-empty-description")}
        action={
          <Button icon={RefreshCw} isLoading={scan.isPending} onClick={() => scan.mutate()}>
            {t("action-scan-now")}
          </Button>
        }
      />
    );
  }
  return (
    <div className="flex flex-col gap-10 p-8">
      {rows.resume && <ResumeBanner key={rows.resume.id} game={rows.resume} />}
      <div className="flex flex-wrap gap-2">
        <Button variant="secondary" icon={Sparkles} onClick={() => setOpenDialog("picker")}>
          {t("picker-open")}
        </Button>
        <Button variant="ghost" icon={Dices} onClick={() => setOpenDialog("roulette")}>
          {t("roulette-open")}
        </Button>
        <Link to="/library?short=yes" className={buttonClasses("ghost", "md")}>
          <Timer aria-hidden size={16} />
          {t("home-short-sessions", { minutes: SHORT_SESSION_MINUTES })}
        </Link>
      </div>
      <PlayPickerDialog isOpen={openDialog === "picker"} onClose={() => setOpenDialog(null)} />
      <BacklogRouletteDialog
        isOpen={openDialog === "roulette"}
        onClose={() => setOpenDialog(null)}
      />
      <div className="grid gap-4 lg:grid-cols-3">
        <PlaytimePanel />
        <AchievementsPanel />
        <CommunityPanel />
      </div>
      <HomeAccountSetup />
      {rows.recentlyPlayed.length > 0 && (
        <GameRow
          title={t("home-recently-played")}
          games={rows.recentlyPlayed}
          seeAllHref="/library?sort=recent"
        />
      )}
      <GameRow
        title={t("home-recent")}
        games={rows.recentlyAdded}
        seeAllHref="/library?sort=added"
      />
      {rows.installed.length > 0 && (
        <GameRow
          title={t("home-installed")}
          games={rows.installed}
          seeAllHref="/library?installed=yes"
        />
      )}
      {rows.quick.length > 0 && (
        <GameRow
          title={t("home-quick", { minutes: SHORT_SESSION_MINUTES })}
          games={rows.quick}
          seeAllHref="/library?short=yes"
        />
      )}
    </div>
  );
}

/** The last game played, wide, with Play: one click back into it. */
function ResumeBanner({ game }: { game: GameSummary }) {
  const { t, locale } = useI18n();
  const detail = useGame(game.id);
  const art = fileUrl(game.hero_path ?? game.header_path);
  const logo = fileUrl(detail.data?.logo_path ?? null);
  useEffect(() => keepArtReady(art), [art]);
  return (
    <section
      aria-labelledby="resume-title"
      data-still-images
      className="relative flex min-h-80 items-end overflow-hidden rounded-lg bg-surface"
    >
      {art && (
        <img
          src={art}
          alt=""
          // Held since the last visit, so it comes back with the page and not after it.
          decoding="sync"
          className="absolute inset-0 h-full w-full object-cover"
          draggable={false}
        />
      )}
      {/* The only gradient allowed: a scrim so text stays readable over art. */}
      <div
        aria-hidden
        className="absolute inset-0 bg-gradient-to-t from-canvas via-canvas/50 to-transparent"
      />
      <div className="hero-words relative flex w-full flex-col gap-4 p-6">
        <p className="font-semibold text-fg-muted text-sm">{t("home-continue")}</p>
        {logo ? (
          <img
            src={logo}
            alt={game.title}
            decoding="sync"
            id="resume-title"
            className="max-h-24 max-w-sm self-start object-contain object-left"
          />
        ) : (
          <h2 id="resume-title" className="font-semibold text-3xl text-fg">
            {game.title}
          </h2>
        )}
        <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
          {detail.data ? <PlayButton game={detail.data} /> : <Skeleton className="h-12 w-44" />}
          <Link to={`/game/${game.id}`} className={buttonClasses("secondary", "lg")}>
            {t("home-open-game")}
          </Link>
          <dl className="flex gap-6 text-sm">
            {game.last_played !== null && (
              <div className="flex items-center gap-2">
                <Clock aria-hidden size={16} className="text-fg-subtle" />
                <dt className="sr-only">{t("home-last-played")}</dt>
                <dd className="text-fg-muted">{formatRelativeTime(locale, game.last_played)}</dd>
              </div>
            )}
            <div className="flex items-center gap-2">
              <ChartColumn aria-hidden size={16} className="text-fg-subtle" />
              <dt className="sr-only">{t("stats-total-playtime")}</dt>
              <dd className="text-fg-muted tabular-nums">
                {formatPlaytime(locale, game.playtime_minutes)}
              </dd>
            </div>
          </dl>
        </div>
      </div>
    </section>
  );
}

function Panel({
  title,
  icon: Icon,
  href,
  children,
}: {
  title: string;
  icon: typeof Trophy;
  href: string | null;
  children: ReactNode;
}) {
  const t = useT();
  return (
    // As tall as five rows where the panels sit side by side, so nothing below
    // moves when their content arrives.
    <section className="flex min-h-56 flex-col lg:min-h-80 gap-3 rounded-lg border border-border bg-surface/80 p-4">
      <header className="flex items-center gap-2">
        <Icon aria-hidden size={16} className="text-fg-subtle" />
        <h2 className="flex-1 font-semibold text-fg">{title}</h2>
        {href && (
          <Link to={href} className="text-accent text-sm hover:text-accent-hover">
            {t("action-see-all")}
          </Link>
        )}
      </header>
      {children}
    </section>
  );
}

function PanelSkeleton() {
  return (
    <div className="flex flex-col gap-1" aria-busy="true">
      <Skeleton className="h-12" />
      <Skeleton className="h-12" />
      <Skeleton className="h-12" />
    </div>
  );
}

function PanelEmpty({ children }: { children: ReactNode }) {
  return <p className="fade-in my-auto text-center text-fg-subtle text-sm">{children}</p>;
}

function PlaytimePanel() {
  const { t, locale } = useI18n();
  const stats = useQuery(libraryStatsQuery);
  const now = new Date();
  const thisMonth =
    stats.data?.history.find(
      (month) => month.year === now.getFullYear() && month.month === now.getMonth() + 1,
    )?.minutes ?? 0;
  return (
    <Panel title={t("home-your-playtime")} icon={ChartColumn} href="/stats">
      {stats.isPending && <PanelSkeleton />}
      {stats.isLoadingError && (
        <QueryError error={stats.error} onRetry={() => void stats.refetch()} />
      )}
      {stats.data !== undefined &&
        (stats.data.total_minutes === 0 ? (
          <PanelEmpty>{t("stats-none-played")}</PanelEmpty>
        ) : (
          <dl className="list-in grid grid-cols-2 gap-4">
            <Figure label={t("stats-total-playtime")}>
              {formatPlaytime(locale, stats.data.total_minutes)}
            </Figure>
            <Figure label={t("home-this-month")}>{formatPlaytime(locale, thisMonth)}</Figure>
            <Figure label={t("stats-current-streak")} icon={Flame}>
              {t("days", { count: stats.data.current_streak_days })}
            </Figure>
            <Figure label={t("stats-games-played")}>
              {t("stats-of-total", {
                count: stats.data.played_count,
                total: stats.data.game_count,
              })}
            </Figure>
          </dl>
        ))}
    </Panel>
  );
}

function Figure({
  label,
  icon: Icon,
  children,
}: {
  label: string;
  icon?: typeof Flame;
  children: string;
}) {
  return (
    <div className="flex flex-col gap-1">
      <dt className="text-fg-subtle text-xs">{label}</dt>
      <dd className="flex items-center gap-1.5 font-semibold text-fg text-lg tabular-nums">
        {Icon && <Icon aria-hidden size={16} className="text-fg-subtle" />}
        {/* Keyed by the value: one that changes while Home is open fades over. */}
        <span key={children} className="fade-in">
          {children}
        </span>
      </dd>
    </div>
  );
}

function AchievementsPanel() {
  const t = useT();
  const unlocks = useQuery({ queryKey: keys.recentUnlocks, queryFn: api.getRecentUnlocks });
  return (
    <Panel title={t("home-recent-achievements")} icon={Trophy} href={null}>
      {unlocks.isPending && <PanelSkeleton />}
      {unlocks.isLoadingError && (
        <QueryError error={unlocks.error} onRetry={() => void unlocks.refetch()} />
      )}
      {unlocks.data !== undefined &&
        (unlocks.data.length === 0 ? (
          <PanelEmpty>{t("home-achievements-empty")}</PanelEmpty>
        ) : (
          <ul className="list-in flex flex-col gap-1">
            {unlocks.data.slice(0, PANEL_ITEMS).map((unlock) => (
              <UnlockRow key={`${unlock.game_id}:${unlock.achievement.api_name}`} unlock={unlock} />
            ))}
          </ul>
        ))}
    </Panel>
  );
}

function UnlockRow({ unlock }: { unlock: RecentUnlock }) {
  const { locale } = useI18n();
  const icon = fileUrl(unlock.achievement.icon_path);
  return (
    <li>
      <Link
        to={`/game/${unlock.game_id}`}
        className="flex items-center gap-3 rounded-sm p-1.5 outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus"
      >
        {icon ? (
          <img src={icon} alt="" width={36} height={36} className="size-9 shrink-0 rounded-sm" />
        ) : (
          <span className="flex size-9 shrink-0 items-center justify-center rounded-sm bg-surface-raised text-fg-subtle">
            <Trophy aria-hidden size={16} />
          </span>
        )}
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="truncate text-fg text-sm">{unlock.achievement.title}</span>
          <span className="truncate text-fg-subtle text-xs">{unlock.game_title}</span>
        </span>
        {unlock.achievement.unlocked_at !== null && (
          <span className="shrink-0 text-fg-subtle text-xs">
            {formatRelativeTime(locale, unlock.achievement.unlocked_at)}
          </span>
        )}
      </Link>
    </li>
  );
}

function CommunityPanel() {
  const t = useT();
  const depot = useDepotStatus();
  const isLinked = depot.data?.is_linked ?? false;
  const feed = useQuery({
    queryKey: keys.homeFeed,
    queryFn: () => api.getFeed(null),
    enabled: isLinked,
  });
  return (
    <Panel title={t("home-community")} icon={Users} href={isLinked ? "/friends" : null}>
      {(depot.isPending || (isLinked && feed.isPending)) && <PanelSkeleton />}
      {depot.isLoadingError && (
        <QueryError error={depot.error} onRetry={() => void depot.refetch()} />
      )}
      {depot.data !== undefined && !isLinked && (
        <div className="my-auto flex flex-col items-center gap-3">
          <PanelEmpty>{t("home-community-unlinked")}</PanelEmpty>
          <Link to="/settings" className={buttonClasses("secondary", "sm")}>
            {t("home-link-depot")}
          </Link>
        </div>
      )}
      {isLinked && feed.isLoadingError && (
        <QueryError error={feed.error} onRetry={() => void feed.refetch()} />
      )}
      {isLinked &&
        feed.data !== undefined &&
        (feed.data.items.length === 0 ? (
          <PanelEmpty>{t("home-community-empty")}</PanelEmpty>
        ) : (
          <ul className="list-in flex flex-col gap-1">
            {feed.data.items.slice(0, PANEL_ITEMS).map((activity) => (
              <ActivityRow key={activity.id} activity={activity} />
            ))}
          </ul>
        ))}
    </Panel>
  );
}

function ActivityRow({ activity }: { activity: Activity }) {
  const { t, locale } = useI18n();
  const kind = activity.kind;
  return (
    <li className="flex flex-col gap-0.5 rounded-sm p-1.5">
      <span className={cx("text-fg text-sm", kind.kind !== "post" && "line-clamp-2")}>
        {headline(t, locale, activity)}
      </span>
      {kind.kind === "post" && (
        <span className="line-clamp-2 text-fg-muted text-sm">{kind.body}</span>
      )}
      <span className="text-fg-subtle text-xs">
        {formatRelativeTime(locale, activity.created_at)}
      </span>
    </li>
  );
}
