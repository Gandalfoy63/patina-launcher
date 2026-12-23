import type { DepotRecap } from "@patina/bindings/DepotRecap";
import type { PersonalRecap } from "@patina/bindings/PersonalRecap";
import type { RecapGame } from "@patina/bindings/RecapGame";
import type { RecapPerson } from "@patina/bindings/RecapPerson";
import type { TopGame } from "@patina/bindings/TopGame";
import type { YearInReview as Review } from "@patina/bindings/YearInReview";
import { Button, cx, EmptyState, IconButton, Select, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CalendarRange, ChevronLeft, ChevronRight, CircleCheck, Send, X } from "lucide-react";
import { type CSSProperties, type ReactNode, useCallback, useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { useNavigate, useParams } from "react-router";
import { describeError, QueryError } from "../components/ErrorMessage";
import { GoalList } from "../components/Progression";
import { type Translate, useI18n } from "../i18n/I18nProvider";
import { formatPlaytime } from "../lib/format";
import { api, fileUrl } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { keys, useDepotStatus } from "../lib/queries";
import "../components/home-motion.css";
import "./recap.css";

/** One size for every slide and for the skeleton: the bar on top and the buttons never move. */
const STORY_SIZE = "h-full max-h-176 min-h-96 w-full max-w-2xl";
/** Just after the leaving slide is gone (recap.css). */
const LEAVE_MS = 180;

/** Shown full window over the shell, so the shell's controller navigation still works. */
export function YearInReview() {
  const { t } = useI18n();
  const navigate = useNavigate();
  const { year: yearParam } = useParams();
  const years = useQuery({ queryKey: keys.reviewYears, queryFn: api.getReviewYears });
  const requested = yearParam ? Number(yearParam) : null;
  const year = requested ?? years.data?.[0] ?? null;
  const close = useCallback(() => {
    if (window.history.length > 1) navigate(-1);
    else navigate("/stats");
  }, [navigate]);

  let content: ReactNode;
  if (years.isPending) {
    content = <Skeleton className={STORY_SIZE} />;
  } else if (years.isLoadingError) {
    content = <QueryError error={years.error} onRetry={() => void years.refetch()} />;
  } else if (year === null || !years.data.includes(year)) {
    content = (
      <EmptyState
        icon={CalendarRange}
        title={t("recap-empty-title")}
        description={t("recap-empty-description")}
      />
    );
  } else {
    content = (
      <Story
        key={year}
        year={year}
        years={years.data}
        onYear={(next) => navigate(`/recap/${next}`, { replace: true })}
        onClose={close}
      />
    );
  }

  // Outside the page's region, which is a layer of its own and would hold it in.
  return createPortal(
    <div
      role="dialog"
      aria-modal="true"
      aria-label={t("recap-label")}
      className="fade-in fixed inset-0 z-50 flex flex-col bg-canvas"
    >
      <div className="flex justify-end p-4">
        <IconButton icon={X} label={t("action-close")} onClick={close} />
      </div>
      <div className="flex min-h-0 flex-1 items-center justify-center overflow-y-auto px-8 pb-8">
        {content}
      </div>
    </div>,
    document.body,
  );
}

type Slide = { id: string; content: ReactNode };

/** The slide shown, and the one still stepping aside after a move. */
type Position = { index: number; leaving: number | null; direction: 1 | -1 };

function Story({
  year,
  years,
  onYear,
  onClose,
}: {
  year: number;
  years: number[];
  onYear: (year: number) => void;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const depot = useDepotStatus();
  const isLinked = depot.data?.is_linked ?? false;
  const review = useQuery({
    queryKey: [...keys.reviewYears, year],
    queryFn: () => api.getYearInReview(year),
  });
  const personal = useQuery({
    queryKey: ["social", "recap", year],
    queryFn: () => api.getPersonalRecap(year),
    enabled: isLinked,
  });
  const depotRecap = useQuery({
    queryKey: ["social", "depot-recap", year],
    queryFn: () => api.getDepotRecap(year),
    enabled: isLinked,
  });
  const [position, setPosition] = useState<Position>({ index: 0, leaving: null, direction: 1 });

  const slides: Slide[] = [];
  if (review.data) {
    const data = review.data;
    slides.push({
      id: "intro",
      content: <Intro review={data} years={years} onYear={onYear} />,
    });
    if (data.top_games.length > 0) {
      slides.push({
        id: "games",
        content: (
          <Section title={t("recap-top-games")}>
            <GameList games={data.top_games} />
          </Section>
        ),
      });
    }
    slides.push({ id: "highlights", content: <Highlights review={data} /> });
    if (data.games_beaten.length > 0) {
      slides.push({
        id: "beaten",
        content: (
          <Section title={t("recap-beaten", { count: data.games_beaten.length })}>
            <GameList games={data.games_beaten} />
          </Section>
        ),
      });
    }
    if (data.genres.length > 0) {
      slides.push({ id: "taste", content: <Taste review={data} /> });
    }
    if (data.goals.length > 0) {
      slides.push({
        id: "goals",
        content: (
          <Section
            title={t("recap-goals", {
              done: data.goals.filter((goal) => goal.progress >= goal.target).length,
              count: data.goals.length,
            })}
          >
            <GoalList goals={data.goals} />
          </Section>
        ),
      });
    }
    if (isLinked) {
      slides.push({
        id: "friends",
        content: <Loaded query={personal}>{(recap) => <Together recap={recap} />}</Loaded>,
      });
      slides.push({
        id: "depot",
        content: <Loaded query={depotRecap}>{(recap) => <DepotYear recap={recap} />}</Loaded>,
      });
      slides.push({ id: "share", content: <Share review={data} /> });
    }
  }
  const last = Math.max(slides.length - 1, 0);
  const current = Math.min(position.index, last);
  const move = useCallback(
    (direction: 1 | -1) =>
      setPosition((value) => {
        const from = Math.min(value.index, last);
        const to = Math.min(Math.max(from + direction, 0), last);
        return to === from ? value : { index: to, leaving: from, direction };
      }),
    [last],
  );
  const previous = useCallback(() => move(-1), [move]);
  const next = useCallback(() => move(1), [move]);

  // On a timer, not on the end of the animation, which a hidden window may never report.
  useEffect(() => {
    if (position.leaving === null) return;
    const timer = window.setTimeout(
      () => setPosition((value) => ({ ...value, leaving: null })),
      LEAVE_MS,
    );
    return () => window.clearTimeout(timer);
  }, [position]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      // An open list or a focused field keeps its own arrow keys.
      if (event.defaultPrevented || event.target instanceof HTMLInputElement) return;
      if (event.key === "ArrowRight" || event.key === "PageDown") next();
      else if (event.key === "ArrowLeft" || event.key === "PageUp") previous();
      else if (event.key === "Escape") onClose();
      else return;
      event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [next, previous, onClose]);

  if (review.isPending) return <Skeleton className={STORY_SIZE} />;
  if (review.isLoadingError) {
    return <QueryError error={review.error} onRetry={() => void review.refetch()} />;
  }
  if (review.data.total_minutes === 0) {
    return (
      <EmptyState
        icon={CalendarRange}
        title={t("recap-empty-title")}
        description={t("recap-empty-description")}
      />
    );
  }
  return (
    <div className={cx("fade-in flex flex-col gap-6", STORY_SIZE)}>
      <ol
        className="flex gap-1"
        aria-label={t("recap-progress", { current: current + 1, total: slides.length })}
      >
        {slides.map((slide, step) => (
          <li
            key={slide.id}
            aria-current={step === current ? "step" : undefined}
            className="h-1 flex-1 overflow-hidden rounded-sm bg-surface-hover"
          >
            <div
              className="recap-step h-full bg-accent"
              style={{ transform: `scaleX(${step <= current ? 1 : 0})` }}
            />
          </li>
        ))}
      </ol>
      {/* Slides lie on top of each other and scroll on their own, so a move changes no height. */}
      <div
        className="relative min-h-0 flex-1"
        aria-live="polite"
        style={{ "--recap-direction": position.direction } as CSSProperties}
      >
        {slides.map((slide, step) => {
          const isLeaving = step === position.leaving && step !== current;
          if (step !== current && !isLeaving) return null;
          return (
            <div
              key={slide.id}
              data-leaving={isLeaving || undefined}
              aria-hidden={isLeaving || undefined}
              inert={isLeaving}
              // The margin leaves room for focus rings, which the scrolling edge would cut.
              className="recap-slide absolute -inset-2 overflow-y-auto overflow-x-hidden p-2"
            >
              {slide.content}
            </div>
          );
        })}
      </div>
      <div className="flex items-center justify-between">
        <Button variant="secondary" icon={ChevronLeft} disabled={current === 0} onClick={previous}>
          {t("action-previous")}
        </Button>
        <span className="text-fg-muted text-sm tabular-nums">
          {t("recap-step", { current: current + 1, total: slides.length })}
        </span>
        {current < last ? (
          <Button variant="secondary" icon={ChevronRight} onClick={next}>
            {t("action-next")}
          </Button>
        ) : (
          <Button variant="secondary" onClick={onClose}>
            {t("action-done")}
          </Button>
        )}
      </div>
    </div>
  );
}

function Loaded<T>({
  query,
  children,
}: {
  query: {
    isPending: boolean;
    isLoadingError: boolean;
    error: unknown;
    data?: T;
    refetch: () => unknown;
  };
  children: (data: T) => ReactNode;
}) {
  if (query.isPending) return <Skeleton className="h-80" />;
  if (query.isLoadingError || query.data === undefined) {
    return <QueryError error={query.error} onRetry={() => void query.refetch()} />;
  }
  return <div className="fade-in">{children(query.data)}</div>;
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-4">
      <h2 className="font-semibold text-2xl text-fg">{title}</h2>
      {children}
    </section>
  );
}

function BigFigure({ value, label }: { value: string; label: string }) {
  return (
    <div className="flex flex-col gap-1 rounded-lg border border-border bg-surface p-4">
      <span className="font-semibold text-3xl text-fg tabular-nums">{value}</span>
      <span className="text-fg-muted">{label}</span>
    </div>
  );
}

function Intro({
  review,
  years,
  onYear,
}: {
  review: Review;
  years: number[];
  onYear: (year: number) => void;
}) {
  const { locale, t } = useI18n();
  return (
    <section className="flex flex-col gap-6">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <h1 className="font-semibold text-3xl text-fg">
          {t("recap-title", { year: review.year })}
        </h1>
        {years.length > 1 && (
          <Select
            aria-label={t("recap-year")}
            value={String(review.year)}
            onChange={(value) => onYear(Number(value))}
            options={years.map((year) => ({ value: String(year), label: String(year) }))}
          />
        )}
      </div>
      <div className="list-in grid grid-cols-1 gap-4 sm:grid-cols-3">
        <BigFigure
          value={formatPlaytime(locale, review.total_minutes)}
          label={t("recap-playtime")}
        />
        <BigFigure
          value={String(review.games_played)}
          label={t("recap-games-played", { count: review.games_played })}
        />
        <BigFigure
          value={String(review.days_played)}
          label={t("recap-days-played", { count: review.days_played })}
        />
      </div>
    </section>
  );
}

function GameList({ games }: { games: TopGame[] }) {
  const { locale } = useI18n();
  return (
    <ol className="list-in flex flex-col gap-2">
      {games.map((game, position) => {
        const cover = fileUrl(game.cover_path);
        return (
          <li key={game.game_id} className="flex items-center gap-4 rounded-md bg-surface p-2">
            <span className="w-6 text-right text-fg-muted tabular-nums">{position + 1}</span>
            <div className="aspect-[2/3] w-12 shrink-0 overflow-hidden rounded-sm bg-surface-hover">
              {cover && (
                <img src={cover} alt="" loading="lazy" className="h-full w-full object-cover" />
              )}
            </div>
            <span className="min-w-0 flex-1 truncate font-semibold text-fg">{game.title}</span>
            {game.minutes > 0 && (
              <span className="text-fg-muted tabular-nums">
                {formatPlaytime(locale, game.minutes)}
              </span>
            )}
          </li>
        );
      })}
    </ol>
  );
}

function monthName(locale: string, year: number, month: number): string {
  return new Intl.DateTimeFormat(locale, { month: "long", timeZone: "UTC" }).format(
    Date.UTC(year, month - 1, 1),
  );
}

function Highlights({ review }: { review: Review }) {
  const { locale, t } = useI18n();
  return (
    <Section title={t("recap-highlights")}>
      <div className="list-in grid grid-cols-1 gap-4 sm:grid-cols-2">
        {review.top_platform && (
          <BigFigure
            value={platformLabel(t, review.top_platform.platform)}
            label={t("recap-top-platform", {
              playtime: formatPlaytime(locale, review.top_platform.minutes),
            })}
          />
        )}
        {review.busiest_month && (
          <BigFigure
            value={monthName(locale, review.busiest_month.year, review.busiest_month.month)}
            label={t("recap-busiest-month", {
              playtime: formatPlaytime(locale, review.busiest_month.minutes),
            })}
          />
        )}
        <BigFigure
          value={String(review.session_count)}
          label={t("recap-sessions", { count: review.session_count })}
        />
      </div>
    </Section>
  );
}

function shiftLabel(t: Translate, locale: string, previous: number): string {
  if (previous === 0) return t("recap-genre-new");
  return t("recap-genre-before", { playtime: formatPlaytime(locale, previous) });
}

function Taste({ review }: { review: Review }) {
  const { locale, t } = useI18n();
  return (
    <Section title={t("recap-taste")}>
      <ul className="list-in flex flex-col gap-2">
        {review.genres.map((genre) => (
          <li
            key={genre.genre}
            className="flex items-center justify-between gap-4 rounded-md bg-surface p-3"
          >
            <span className="font-semibold text-fg">{genre.genre}</span>
            <span className="flex flex-col items-end text-sm tabular-nums">
              <span className="text-fg">{formatPlaytime(locale, genre.minutes)}</span>
              <span className="text-fg-muted">{shiftLabel(t, locale, genre.previous_minutes)}</span>
            </span>
          </li>
        ))}
      </ul>
    </Section>
  );
}

function Together({ recap }: { recap: PersonalRecap }) {
  const { locale, t } = useI18n();
  const partner = recap.most_played_with;
  const rare = recap.rarest_achievement;
  return (
    <Section title={t("recap-together")}>
      {!partner && !rare && <p className="text-fg-muted">{t("recap-together-empty")}</p>}
      <div className="list-in grid grid-cols-1 gap-4">
        {partner && (
          <BigFigure
            value={partner.person.display_name}
            label={t("recap-played-with", { playtime: formatPlaytime(locale, partner.minutes) })}
          />
        )}
        {rare && (
          <BigFigure
            value={rare.title}
            label={t("recap-rarest", {
              game: rare.game.title,
              count: rare.unlocked_by,
              players: rare.players,
            })}
          />
        )}
      </div>
    </Section>
  );
}

function PeopleList({ people }: { people: RecapPerson[] }) {
  const { locale } = useI18n();
  return (
    <ol className="flex flex-col gap-1">
      {people.map((entry) => (
        <li key={entry.person.id} className="flex justify-between gap-4">
          <span className="truncate text-fg">{entry.person.display_name}</span>
          <span className="text-fg-muted tabular-nums">
            {formatPlaytime(locale, entry.minutes)}
          </span>
        </li>
      ))}
    </ol>
  );
}

function DepotGames({ games }: { games: RecapGame[] }) {
  const { locale, t } = useI18n();
  return (
    <ol className="flex flex-col gap-1">
      {games.map((entry) => (
        <li key={entry.game.game_key} className="flex justify-between gap-4">
          <span className="truncate text-fg">{entry.game.title}</span>
          <span className="shrink-0 text-fg-muted tabular-nums">
            {t("recap-depot-game", {
              playtime: formatPlaytime(locale, entry.minutes),
              count: entry.players,
            })}
          </span>
        </li>
      ))}
    </ol>
  );
}

function DepotYear({ recap }: { recap: DepotRecap }) {
  const { locale, t } = useI18n();
  return (
    <Section title={t("recap-depot")}>
      <div className="list-in grid grid-cols-2 gap-4 sm:grid-cols-4">
        <BigFigure
          value={formatPlaytime(locale, recap.total_minutes)}
          label={t("recap-playtime")}
        />
        <BigFigure
          value={String(recap.players)}
          label={t("recap-players", { count: recap.players })}
        />
        <BigFigure
          value={String(recap.new_games)}
          label={t("recap-new-games", { count: recap.new_games })}
        />
        <BigFigure
          value={String(recap.requests_fulfilled)}
          label={t("recap-requests", { count: recap.requests_fulfilled })}
        />
      </div>
      {recap.most_played.length > 0 && (
        <div className="flex flex-col gap-2">
          <h3 className="font-semibold text-fg">{t("recap-depot-most-played")}</h3>
          <DepotGames games={recap.most_played} />
        </div>
      )}
      {recap.most_active.length > 0 && (
        <div className="flex flex-col gap-2">
          <h3 className="font-semibold text-fg">{t("recap-depot-most-active")}</h3>
          <PeopleList people={recap.most_active} />
        </div>
      )}
      {recap.played_together.length > 0 && (
        <div className="flex flex-col gap-2">
          <h3 className="font-semibold text-fg">{t("recap-depot-together")}</h3>
          <DepotGames games={recap.played_together} />
        </div>
      )}
      <p className="text-fg-muted text-sm">{t("recap-depot-privacy")}</p>
    </Section>
  );
}

/** Posting is the person's choice: nothing goes to the feed unless they press the button. */
function Share({ review }: { review: Review }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const top = review.top_games[0];
  const body = top
    ? t("recap-post-top", {
        year: review.year,
        playtime: formatPlaytime(locale, review.total_minutes),
        title: top.title,
      })
    : t("recap-post", {
        year: review.year,
        playtime: formatPlaytime(locale, review.total_minutes),
      });
  const post = useMutation({
    mutationFn: () => api.createPost({ body, game: null, visibility: "friends" }),
    onSuccess: () => client.invalidateQueries({ queryKey: ["social"] }),
  });
  return (
    <Section title={t("recap-share")}>
      <p className="text-fg-muted">{t("recap-share-hint")}</p>
      <blockquote className="rounded-md border border-border bg-surface p-4 text-fg">
        {body}
      </blockquote>
      {post.isSuccess ? (
        <p role="status" className="reveal-in flex min-h-10 items-center gap-2 text-success">
          <CircleCheck aria-hidden size={16} className="land-in" />
          {t("recap-shared")}
        </p>
      ) : (
        <Button
          variant="secondary"
          icon={Send}
          className="self-start"
          isLoading={post.isPending}
          onClick={() => post.mutate()}
        >
          {t("action-post-to-feed")}
        </Button>
      )}
      {post.isError && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, post.error)}
        </p>
      )}
    </Section>
  );
}
