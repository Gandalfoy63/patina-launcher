import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import type { GameNightSeat } from "@patina/bindings/GameNightSeat";
import type { GameSummary } from "@patina/bindings/GameSummary";
import {
  Button,
  buttonClasses,
  EmptyState,
  Field,
  isMotionReduced,
  Select,
  Skeleton,
} from "@patina/ui";
import { type QueryClient, useQuery, useQueryClient } from "@tanstack/react-query";
import { Gamepad2, Info, Moon, RefreshCw } from "lucide-react";
import {
  memo,
  type ReactNode,
  type RefObject,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { flushSync } from "react-dom";
import { Link, useNavigate } from "react-router";
import { CardRow, CardRowSkeleton } from "../components/CardRow";
import { DiscoverCard, itemHref } from "../components/DiscoverCard";
import { describeError, QueryError } from "../components/ErrorMessage";
import { GameCard, useCardLook } from "../components/GameCard";
import { useI18n } from "../i18n/I18nProvider";
import { keepArtReady } from "../lib/artMemory";
import { useBigPicture, useSetGameNight, useSetGameNightSeat } from "../lib/bigPicture";
import { platformFamily, setFeedbackFamily } from "../lib/feedback";
import { formatPlaytime } from "../lib/format";
import { useGamepadAction } from "../lib/gamepadActions";
import { type HeroArt, setHeroArt } from "../lib/heroStage";
import { api, fileUrl } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { isLocalParty } from "../lib/multiplayer";
import {
  gameQuery,
  keys,
  NO_FILTERS,
  useBootstrap,
  useCatalogRefresh,
  useGame,
  useGames,
  useImportLibrary,
} from "../lib/queries";
import { PlayButton } from "./GamePage";
import "../components/home-motion.css";

const ROW_LENGTH = 20;
/** The hero follows focus that stays this long: longer than one step of a held direction. */
const SETTLE_MS = 160;
/** The next game's words wait at most this long for its details and logo. */
const READY_LIMIT_MS = 400;
const TITLE_FADE_MS = 200;

type Entry = { kind: "game"; game: GameSummary } | { kind: "item"; item: DiscoverItem };
/** The cards of the rows by focus key, in the order they are shown. */
type Entries = Map<string, Entry>;

/** Where the user was, for the way back: the card, and how far the page and its rows were scrolled. */
const place = { key: null as string | null, top: 0, rows: new Map<string, number>() };

/** The same game can be in two rows, so a card is named by its row too. */
const focusKey = (row: string, id: string) => `${row} ${id}`;
const rowOf = (key: string | null) => key?.split(" ")[0];

function artOf(entry: Entry): HeroArt | null {
  const art = entry.kind === "game" ? entry.game : entry.item;
  const wide = entry.kind === "game" ? entry.game.large_hero_path : null;
  const sharp = fileUrl(wide ?? art.hero_path);
  if (sharp) return { src: sharp, isSoft: false };
  // Far smaller than the screen: blurred on purpose instead of stretched.
  const small = fileUrl(art.header_path ?? art.cover_path);
  return small ? { src: small, isSoft: true } : null;
}

const familyOf = (entry: Entry | undefined) =>
  platformFamily(entry?.kind === "game" ? entry.game.platform : entry?.item.platforms[0]);

const GUEST = "guest";

/** Who holds each connected controller: a local profile, or a guest. */
function GameNightSeats({ seats }: { seats: GameNightSeat[] }) {
  const { t } = useI18n();
  const bootstrap = useBootstrap();
  const setSeat = useSetGameNightSeat();
  const profiles = bootstrap.data?.profiles ?? [];
  if (seats.length === 0) {
    return <p className="fade-in w-full text-fg-muted text-sm">{t("game-night-no-controllers")}</p>;
  }
  return (
    <fieldset className="fade-in flex w-full flex-col gap-3">
      <legend className="mb-2 text-fg-muted text-sm">{t("game-night-seats-hint")}</legend>
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-3">
        {seats.map((seat, index) => (
          <li key={seat.controller}>
            <Field label={t("game-night-controller", { number: index + 1, name: seat.name })}>
              {(id) => (
                <Select
                  id={id}
                  value={seat.profile_id ?? GUEST}
                  disabled={setSeat.isPending || bootstrap.isPending}
                  onChange={(value) =>
                    setSeat.mutate({
                      controller: seat.controller,
                      profileId: value === GUEST ? null : value,
                    })
                  }
                  options={[
                    { value: GUEST, label: t("game-night-guest") },
                    ...profiles.map((profile) => ({ value: profile.id, label: profile.name })),
                  ]}
                />
              )}
            </Field>
          </li>
        ))}
      </ul>
      {setSeat.isError && (
        <p role="alert" className="reveal-in text-danger">
          {describeError(t, setSeat.error)}
        </p>
      )}
    </fieldset>
  );
}

/** Starts or ends game night, and says what it changes. */
function GameNightBar({ isOn, seats }: { isOn: boolean; seats: GameNightSeat[] }) {
  const { t } = useI18n();
  const setGameNight = useSetGameNight();
  return (
    <div className="flex flex-wrap items-center gap-4 rounded-lg border border-border bg-surface px-6 py-4">
      <Moon aria-hidden className="size-6 text-accent" />
      <div className="flex min-w-0 flex-1 flex-col">
        <span key={String(isOn)} className="fade-in font-semibold text-fg">
          {isOn ? t("game-night-on") : t("game-night-title")}
        </span>
        <span className="text-fg-muted text-sm">{t("game-night-description")}</span>
      </div>
      <Button
        variant={isOn ? "secondary" : "ghost"}
        isLoading={setGameNight.isPending}
        onClick={() => setGameNight.mutate(!isOn)}
      >
        {isOn ? t("game-night-end") : t("game-night-start")}
      </Button>
      {setGameNight.isError && (
        <p role="alert" className="reveal-in w-full text-danger">
          {describeError(t, setGameNight.error)}
        </p>
      )}
      {isOn && <GameNightSeats seats={seats} />}
    </div>
  );
}

function useHomeRows(games: GameSummary[] | undefined) {
  return useMemo(() => {
    const all = games ?? [];
    const byAdded = [...all].sort((left, right) => right.added_at - left.added_at);
    return {
      continuePlaying: all
        .filter((game) => game.is_installed && game.last_played !== null)
        .sort((left, right) => (right.last_played ?? 0) - (left.last_played ?? 0))
        .slice(0, ROW_LENGTH),
      recentlyAdded: byAdded.slice(0, ROW_LENGTH),
      depotArrivals: byAdded
        .filter((game) => !game.is_installed && game.stores.includes("depot"))
        .slice(0, ROW_LENGTH),
      // Most players on one PC first, then the most played.
      partyGames: all
        .filter((game) => game.is_installed && isLocalParty(game.multiplayer))
        .sort(
          (left, right) =>
            (right.multiplayer?.max_local_players ?? 0) -
              (left.multiplayer?.max_local_players ?? 0) ||
            right.playtime_minutes - left.playtime_minutes,
        )
        .slice(0, ROW_LENGTH),
    };
  }, [games]);
}

type HomeRows = ReturnType<typeof useHomeRows>;

/** Every card in the order of the rows below (Rows). */
function listEntries(rows: HomeRows, recommended: DiscoverItem[], isGameNight: boolean): Entries {
  const entries: Entries = new Map();
  const add = (row: string, games: GameSummary[]) => {
    for (const game of games) entries.set(focusKey(row, game.id), { kind: "game", game });
  };
  if (isGameNight) add("party", rows.partyGames);
  add("continue", rows.continuePlaying);
  add("recent", rows.recentlyAdded);
  add("depot", rows.depotArrivals);
  for (const item of recommended) {
    entries.set(focusKey("recommended", item.key), { kind: "item", item });
  }
  return entries;
}

/**
 * Big Picture's Home: the focused game fills the screen with its art, logo
 * and main action, with rows of covers below. Moving focus between covers
 * changes the art, and the accent and menu sounds follow its platform. Focus
 * itself is followed by HomeHero, so a step renders neither page nor rows.
 */
export function BigPictureHome() {
  const { t } = useI18n();
  const games = useGames();
  const scan = useImportLibrary();
  const rows = useHomeRows(games.data);
  const bigPicture = useBigPicture();
  const isGameNight = bigPicture.data?.is_game_night ?? false;
  useCatalogRefresh();
  const discover = useQuery({
    queryKey: keys.discover(NO_FILTERS),
    queryFn: () => api.getDiscover(NO_FILTERS),
  });
  const recommended = useMemo(
    () =>
      discover.data?.rows.find((row) => row.kind === "recommended")?.items.slice(0, ROW_LENGTH) ??
      [],
    [discover.data],
  );
  const entries = useMemo(
    () => listEntries(rows, recommended, isGameNight),
    [rows, recommended, isGameNight],
  );
  const rowsRef = useRef<HTMLDivElement>(null);
  const hasRows = (games.data?.length ?? 0) > 0;
  useKeptPlace(rowsRef, hasRows);

  if (games.isPending) return <BigPictureHomeSkeleton />;
  if (games.isLoadingError) {
    return (
      <div className="p-12">
        <QueryError error={games.error} onRetry={() => void games.refetch()} />
      </div>
    );
  }
  if (!hasRows) {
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
    <div className="flex min-h-full flex-col">
      <HomeHero entries={entries} rowsRef={rowsRef} />
      <div ref={rowsRef} className="wide-rows flex flex-col gap-10 px-12 pb-12">
        <GameNightBar isOn={isGameNight} seats={bigPicture.data?.seats ?? NO_SEATS} />
        <Rows
          rows={rows}
          recommended={recommended}
          isGameNight={isGameNight}
          isLoadingMore={discover.isPending}
        />
        {discover.isLoadingError && (
          <QueryError error={discover.error} onRetry={() => void discover.refetch()} />
        )}
      </div>
    </div>
  );
}

const NO_SEATS: GameNightSeat[] = [];

/** The rows of covers. Memoized: they render for new games, never for a focus step. */
const Rows = memo(function Rows({
  rows,
  recommended,
  isGameNight,
  isLoadingMore,
}: {
  rows: HomeRows;
  recommended: DiscoverItem[];
  isGameNight: boolean;
  isLoadingMore: boolean;
}) {
  const { t } = useI18n();
  const look = useCardLook();
  const lastRow = rowOf(place.key);
  const gameRow = (row: string, title: string, list: GameSummary[], seeAllHref: string) => (
    <div data-row-name={row} className="empty:hidden">
      <CardRow
        title={title}
        items={list}
        getKey={(game) => game.id}
        seeAllHref={seeAllHref}
        isWhole={row === lastRow}
        renderItem={(game) => (
          <div
            data-focus-key={focusKey(row, game.id)}
            data-platform-family={platformFamily(game.platform)}
          >
            <GameCard game={game} look={look} />
          </div>
        )}
      />
    </div>
  );
  return (
    <>
      {isGameNight &&
        (rows.partyGames.length > 0 ? (
          gameRow(
            "party",
            t("game-night-row"),
            rows.partyGames,
            "/library?players=local&installed=yes",
          )
        ) : (
          <p className="text-fg-muted">{t("game-night-no-party-games")}</p>
        ))}
      {gameRow("continue", t("home-continue"), rows.continuePlaying, "/library?sort=recent")}
      {gameRow("recent", t("home-recent"), rows.recentlyAdded, "/library?sort=added")}
      {gameRow("depot", t("big-picture-row-depot"), rows.depotArrivals, "/library?store=depot")}
      {isLoadingMore ? (
        <CardRowSkeleton />
      ) : (
        <div data-row-name="recommended" className="min-w-0 empty:hidden">
          <CardRow
            title={t("discover-row-recommended")}
            items={recommended}
            getKey={(item) => item.key}
            seeAllHref="/discover"
            isWhole={lastRow === "recommended"}
            renderItem={(item) => (
              <div data-focus-key={focusKey("recommended", item.key)}>
                <DiscoverCard item={item} />
              </div>
            )}
          />
        </div>
      )}
    </>
  );
});

/** Puts focus, page and rows back where they were, and notes them while the page is open. */
function useKeptPlace(rowsRef: RefObject<HTMLDivElement | null>, hasRows: boolean) {
  useLayoutEffect(() => {
    const rows = rowsRef.current;
    const page = rows?.closest("main");
    if (!hasRows || !rows || !page) return;
    const isFocusFree = !document.activeElement || document.activeElement === document.body;
    const card = [...rows.querySelectorAll<HTMLElement>("[data-focus-key]")].find(
      (candidate) => candidate.dataset.focusKey === place.key,
    );
    const { top } = place;
    const noteScroll = (event: Event) => {
      if (event.target === page) place.top = page.scrollTop;
      const row = (event.target as HTMLElement).closest<HTMLElement>("[data-row-name]");
      if (row?.dataset.rowName) {
        place.rows.set(row.dataset.rowName, (event.target as HTMLElement).scrollLeft);
      }
    };
    page.addEventListener("scroll", noteScroll, { capture: true, passive: true });
    if (card && isFocusFree) {
      for (const [name, left] of place.rows) {
        rows.querySelector(`[data-row-name="${name}"] ul`)?.scrollTo({ left, behavior: "instant" });
      }
      card.querySelector<HTMLElement>("a[href]")?.focus({ preventScroll: true });
      // After the shell has put the new page at its top, and before it is painted.
      queueMicrotask(() => page.scrollTo({ top, behavior: "instant" }));
    }
    return () => page.removeEventListener("scroll", noteScroll, { capture: true });
  }, [rowsRef, hasRows]);
}

/** Reads what the hero shows of a game, so it changes at once and whole. */
async function readAhead(client: QueryClient, entry: Entry): Promise<void> {
  if (entry.kind === "item") return;
  const read = async () => {
    const detail = await client.ensureQueryData(gameQuery(entry.game.id));
    const logo = fileUrl(detail.logo_path);
    if (!logo) return;
    const image = new Image();
    image.src = logo;
    await image.decode();
  };
  const limit = new Promise<void>((resolve) => setTimeout(resolve, READY_LIMIT_MS));
  // A game that cannot be read says so in the hero itself (GameHero), and a
  // logo that cannot be drawn only shows a little later.
  await Promise.race([read().catch(() => undefined), limit]);
}

/** The cards on both sides are likely next: their details and art are read once the hero is still. */
function readNeighbours(client: QueryClient, entries: Entries, key: string) {
  const cards = [...entries.keys()];
  const index = cards.indexOf(key);
  for (const next of [cards[index + 1], cards[index - 1]]) {
    const entry = next && rowOf(next) === rowOf(key) ? entries.get(next) : undefined;
    if (!entry) continue;
    if (entry.kind === "game") void client.prefetchQuery(gameQuery(entry.game.id));
    keepArtReady(artOf(entry)?.src ?? null);
  }
}

const isFocusLost = () => !document.activeElement || document.activeElement === document.body;

/**
 * The game shown wide. It follows focus in the rows once it stays on a card,
 * and keeps the last one until the next is read: it is never empty.
 */
function HomeHero({
  entries,
  rowsRef,
}: {
  entries: Entries;
  rowsRef: RefObject<HTMLDivElement | null>;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [settledKey, setSettledKey] = useState(place.key);
  // The game may leave its row while it is shown: the first one then takes over.
  const [firstKey] = entries.keys();
  const shownKey = settledKey !== null && entries.has(settledKey) ? settledKey : firstKey;
  const entry = shownKey === undefined ? undefined : entries.get(shownKey);

  const now = useRef({ entries, shownKey });
  now.current = { entries, shownKey };
  /** The card in focus, while the hero still shows another one. */
  const ahead = useRef<{ key: string; timer: number; settling?: Promise<void> } | null>(null);
  const heroRef = useRef<HTMLDivElement>(null);

  const settle = useCallback((): Promise<void> => {
    const next = ahead.current;
    if (!next) return Promise.resolve();
    window.clearTimeout(next.timer);
    next.settling ??= (async () => {
      const wanted = now.current.entries.get(next.key);
      if (wanted) await readAhead(client, wanted);
      if (ahead.current !== next) return;
      ahead.current = null;
      flushSync(() => setSettledKey(next.key));
      readNeighbours(client, now.current.entries, next.key);
    })();
    return next.settling;
  }, [client]);

  useEffect(() => {
    const rows = rowsRef.current;
    if (!rows) return;
    const onFocusIn = (event: FocusEvent) => {
      const card = (event.target as HTMLElement).closest<HTMLElement>("[data-focus-key]");
      const key = card?.dataset.focusKey;
      const focused = key ? now.current.entries.get(key) : undefined;
      if (!key || !focused) return;
      place.key = key;
      setFeedbackFamily(familyOf(focused));
      window.clearTimeout(ahead.current?.timer);
      ahead.current =
        key === now.current.shownKey
          ? null
          : { key, timer: window.setTimeout(() => void settle(), SETTLE_MS) };
    };
    rows.addEventListener("focusin", onFocusIn);
    return () => {
      rows.removeEventListener("focusin", onFocusIn);
      window.clearTimeout(ahead.current?.timer);
      ahead.current = null;
      setFeedbackFamily(undefined);
    };
  }, [rowsRef, settle]);

  const art = entry ? artOf(entry) : null;
  const [src, isSoft] = [art?.src, art?.isSoft ?? false];
  useEffect(() => setHeroArt(src ? { src, isSoft } : null), [src, isSoft]);
  useEffect(() => () => setHeroArt(null), []);

  // The buttons of the game before are gone: focus that was on one stays in the hero.
  const hadFocus = useRef(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: once per game shown
  useEffect(() => {
    if (hadFocus.current && isFocusLost()) focusFirst(heroRef.current);
  }, [shownKey]);

  const press = () => focusable(heroRef.current)?.click();
  useGamepadAction(
    "x",
    t("big-picture-hint-play"),
    () => void settle().then(press),
    entry?.kind === "game",
  );

  if (!entry || shownKey === undefined) return null;
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: catches presses meant for a game that is not shown yet
    <div
      ref={heroRef}
      data-row
      data-platform-family={familyOf(entry)}
      onFocus={() => {
        hadFocus.current = true;
        void settle();
      }}
      onBlur={(event) => {
        // Focus that goes nowhere left with its button: the new one takes it.
        if (event.relatedTarget) hadFocus.current = false;
      }}
      onClickCapture={(event) => {
        if (!ahead.current) return;
        event.preventDefault();
        event.stopPropagation();
        void settle().then(press);
      }}
      className="hero-words flex min-h-[45vh] flex-col justify-end gap-4 px-12 pt-12 pb-8"
    >
      {entry.kind === "game" ? <GameHero game={entry.game} /> : <ItemHero item={entry.item} />}
    </div>
  );
}

const focusable = (root: HTMLElement | null) =>
  root?.querySelector<HTMLElement>("button:not([disabled]), a[href]");

function focusFirst(root: HTMLElement | null) {
  focusable(root)?.focus({ preventScroll: true });
}

/** The name or logo, on a layer it keeps: a new one fades up in its place, from never quite gone. */
function HeroTitle({ entry, children }: { entry: string; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const shown = useRef(entry);
  useLayoutEffect(() => {
    if (shown.current === entry) return;
    shown.current = entry;
    if (isMotionReduced()) return;
    ref.current?.animate([{ opacity: 0.3 }, { opacity: 1 }], {
      duration: TITLE_FADE_MS,
      easing: "ease-out",
    });
  }, [entry]);
  return (
    <div ref={ref} className="flex flex-col gap-4 will-change-[opacity]">
      {children}
    </div>
  );
}

/** X plays (or installs) the focused game without opening its page. */
function GameHero({ game }: { game: GameSummary }) {
  const { locale, t } = useI18n();
  const navigate = useNavigate();
  const detail = useGame(game.id);
  const logo = fileUrl(detail.data?.logo_path);
  const actionRef = useRef<HTMLDivElement>(null);
  const isReady = !detail.isPending;
  // The page opens on Play, unless focus is already somewhere (useKeptPlace).
  useEffect(() => {
    if (isReady && isFocusLost()) focusFirst(actionRef.current);
  }, [isReady]);
  return (
    <>
      <HeroTitle entry={game.id}>
        {detail.isPending ? (
          <Skeleton className="h-32 w-96" />
        ) : logo ? (
          <img
            src={logo}
            alt={game.title}
            decoding="sync"
            className="max-h-32 max-w-[40%] self-start object-contain object-left"
          />
        ) : (
          <h1 className="max-w-3xl font-semibold text-4xl text-fg">{game.title}</h1>
        )}
        <p className="text-fg-muted tabular-nums">
          {platformLabel(t, game.platform)}
          {game.playtime_minutes > 0 && ` · ${formatPlaytime(locale, game.playtime_minutes)}`}
        </p>
      </HeroTitle>
      <div
        ref={actionRef}
        className="flex min-h-12 flex-wrap items-center gap-3 will-change-transform"
      >
        {detail.isPending && <Skeleton className="h-12 w-44" />}
        {detail.isLoadingError && (
          <QueryError error={detail.error} onRetry={() => void detail.refetch()} />
        )}
        {detail.data && <PlayButton key={game.id} game={detail.data} asksLate />}
        <Button
          variant="secondary"
          size="lg"
          icon={Info}
          onClick={() => navigate(`/game/${game.id}`)}
        >
          {t("big-picture-details")}
        </Button>
      </div>
    </>
  );
}

function ItemHero({ item }: { item: DiscoverItem }) {
  const { t } = useI18n();
  const href = itemHref(item);
  return (
    <>
      <HeroTitle entry={item.key}>
        <h1 className="max-w-3xl font-semibold text-4xl text-fg">{item.title}</h1>
      </HeroTitle>
      <div className="flex min-h-12 items-center">
        {href && (
          <Link to={href} className={buttonClasses("secondary", "lg")}>
            <Info aria-hidden size="1.25rem" />
            {t("big-picture-details")}
          </Link>
        )}
      </div>
    </>
  );
}

function BigPictureHomeSkeleton() {
  return (
    <div className="flex flex-col" aria-busy="true">
      <div className="flex min-h-[45vh] flex-col justify-end gap-4 px-12 pb-8">
        <Skeleton className="h-16 w-96" />
        <Skeleton className="h-12 w-44" />
      </div>
      <div className="flex flex-col gap-10 px-12">
        <CardRowSkeleton />
        <CardRowSkeleton />
      </div>
    </div>
  );
}
