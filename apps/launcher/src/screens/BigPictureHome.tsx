import type { DiscoverFilters } from "@patina/bindings/DiscoverFilters";
import type { DiscoverItem } from "@patina/bindings/DiscoverItem";
import type { GameNightSeat } from "@patina/bindings/GameNightSeat";
import type { GameSummary } from "@patina/bindings/GameSummary";
import { Button, buttonClasses, cx, EmptyState, Field, Select, Skeleton } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import { Gamepad2, Info, Moon, RefreshCw } from "lucide-react";
import { type CSSProperties, type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { Link, useNavigate } from "react-router";
import { CardRow, CardRowSkeleton } from "../components/CardRow";
import { DiscoverCard, itemHref } from "../components/DiscoverCard";
import { describeError, QueryError } from "../components/ErrorMessage";
import { GameCard } from "../components/GameCard";
import { useI18n } from "../i18n/I18nProvider";
import { useBigPicture, useSetGameNight, useSetGameNightSeat } from "../lib/bigPicture";
import { platformFamily, setFeedbackFamily } from "../lib/feedback";
import { formatPlaytime } from "../lib/format";
import { useGamepadAction } from "../lib/gamepadActions";
import { api, fileUrl } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { isLocalParty } from "../lib/multiplayer";
import { keys, useBootstrap, useGame, useGames, useImportLibrary } from "../lib/queries";
import { PlayButton } from "./GamePage";
import "../components/home-motion.css";

const ROW_LENGTH = 20;
/** Just after a new hero art has fully covered the one before (home-motion.css). */
const ART_FADE_MS = 420;
/** Arts on top of each other while focus runs along a row. */
const MAX_ART_LAYERS = 3;
/** For a row that takes its skeleton's place: it does not wait its turn on the page again. */
const NO_DELAY = { "--motion-index": 0 } as CSSProperties;
const NO_FILTERS: DiscoverFilters = {
  platform: null,
  genre: null,
  era: null,
  max_price_cents: null,
  ownership: "all",
  players: null,
};

type Focused = { kind: "game"; game: GameSummary } | { kind: "item"; item: DiscoverItem };

function artOf(focused: Focused | null): string | null {
  if (!focused) return null;
  if (focused.kind === "game") {
    const { game } = focused;
    return fileUrl(game.hero_path ?? game.header_path ?? game.cover_path);
  }
  return fileUrl(focused.item.header_path ?? focused.item.cover_path);
}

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

/**
 * Big Picture's Home: the focused game fills the screen with its art, logo
 * and main action, with rows of covers below. Moving focus between covers
 * changes the art, and the accent and menu sounds follow its platform.
 */
export function BigPictureHome() {
  const { t } = useI18n();
  const games = useGames();
  const scan = useImportLibrary();
  const rows = useHomeRows(games.data);
  const bigPicture = useBigPicture();
  const isGameNight = bigPicture.data?.is_game_night ?? false;
  const discover = useQuery({
    queryKey: keys.discover(NO_FILTERS),
    queryFn: () => api.getDiscover(NO_FILTERS),
  });
  const recommended =
    discover.data?.rows.find((row) => row.kind === "recommended")?.items.slice(0, ROW_LENGTH) ?? [];
  const [focused, setFocused] = useState<Focused | null>(null);
  const shown: Focused | null =
    focused ??
    ((rows.continuePlaying[0] ?? rows.recentlyAdded[0])
      ? { kind: "game", game: (rows.continuePlaying[0] ?? rows.recentlyAdded[0]) as GameSummary }
      : null);
  const family = platformFamily(
    shown?.kind === "game" ? shown.game.platform : shown?.item.platforms[0],
  );
  const rowsRef = useRef<HTMLDivElement>(null);
  // Cards say which entry they show; focus landing in one shows its art.
  const entries = useRef(new Map<string, Focused>());
  entries.current = new Map<string, Focused>([
    ...[
      ...rows.partyGames,
      ...rows.continuePlaying,
      ...rows.recentlyAdded,
      ...rows.depotArrivals,
    ].map((game): [string, Focused] => [`game:${game.id}`, { kind: "game", game }]),
    ...recommended.map((item): [string, Focused] => [`item:${item.key}`, { kind: "item", item }]),
  ]);
  useEffect(() => {
    const container = rowsRef.current;
    if (!container) return;
    const onFocusIn = (event: FocusEvent) => {
      const key = (event.target as HTMLElement).closest<HTMLElement>("[data-focus-key]")?.dataset
        .focusKey;
      const entry = key ? entries.current.get(key) : undefined;
      if (entry) setFocused(entry);
    };
    container.addEventListener("focusin", onFocusIn);
    return () => container.removeEventListener("focusin", onFocusIn);
  });

  useEffect(() => {
    setFeedbackFamily(family);
    return () => setFeedbackFamily(undefined);
  }, [family]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: lands once, when the rows first appear
  useEffect(() => {
    const active = document.activeElement;
    if (active && active !== document.body) return;
    rowsRef.current?.querySelector<HTMLElement>("a[href]")?.focus();
  }, [games.isSuccess]);

  if (games.isPending) return <BigPictureHomeSkeleton />;
  if (games.isError) {
    return (
      <div className="p-12">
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

  const gameRow = (title: string, list: GameSummary[], seeAllHref: string) => (
    <CardRow
      title={title}
      items={list}
      getKey={(game) => game.id}
      seeAllHref={seeAllHref}
      renderItem={(game) => (
        <div data-focus-key={`game:${game.id}`}>
          <GameCard game={game} />
        </div>
      )}
    />
  );

  return (
    <div className="flex min-h-full flex-col" data-platform-family={family}>
      <HeroArt source={artOf(shown)} />
      {shown && <Hero focused={shown} />}
      {/* Each row rises on its own, the game night row included when it joins. */}
      <div ref={rowsRef} className="list-in flex animate-none flex-col gap-10 px-12 pb-12">
        <GameNightBar isOn={isGameNight} seats={bigPicture.data?.seats ?? []} />
        {isGameNight &&
          (rows.partyGames.length > 0 ? (
            gameRow(t("game-night-row"), rows.partyGames, "/library?players=local&installed=yes")
          ) : (
            <p className="text-fg-muted">{t("game-night-no-party-games")}</p>
          ))}
        {gameRow(t("home-continue"), rows.continuePlaying, "/library?sort=recent")}
        {gameRow(t("home-recent"), rows.recentlyAdded, "/library?sort=added")}
        {gameRow(t("big-picture-row-depot"), rows.depotArrivals, "/library?store=depot")}
        {discover.isPending ? (
          <CardRowSkeleton />
        ) : (
          recommended.length > 0 && (
            <div className="min-w-0" style={NO_DELAY}>
              <CardRow
                title={t("discover-row-recommended")}
                items={recommended}
                getKey={(item) => item.key}
                seeAllHref="/discover"
                renderItem={(item) => (
                  <div data-focus-key={`item:${item.key}`}>
                    <DiscoverCard item={item} />
                  </div>
                )}
              />
            </div>
          )
        )}
        {discover.isError && (
          <QueryError error={discover.error} onRetry={() => void discover.refetch()} />
        )}
      </div>
    </div>
  );
}

type ArtLayer = { id: number; source: string };

/**
 * The arts to draw, oldest first. A new one joins once it is decoded, so it
 * fades in whole over the one before; arts that focus only passes by never
 * join. The covered ones go on a timer.
 */
function useArtLayers(source: string | null): ArtLayer[] {
  const [layers, setLayers] = useState<ArtLayer[]>([]);
  const nextId = useRef(0);
  useEffect(() => {
    if (!source) {
      setLayers([]);
      return;
    }
    let isCurrent = true;
    const show = () => {
      if (!isCurrent) return;
      const id = nextId.current++;
      setLayers((current) =>
        current.at(-1)?.source === source
          ? current
          : [...current, { id, source }].slice(-MAX_ART_LAYERS),
      );
    };
    const image = new Image();
    image.src = source;
    // An art that cannot be decoded joins too: the wrong game's must not stay.
    image.decode().then(show, show);
    return () => {
      isCurrent = false;
    };
  }, [source]);
  useEffect(() => {
    if (layers.length < 2) return;
    const timer = window.setTimeout(() => setLayers((current) => current.slice(-1)), ART_FADE_MS);
    return () => window.clearTimeout(timer);
  }, [layers]);
  return layers;
}

/** The focused game's art behind the page, under a scrim that keeps text readable. */
function HeroArt({ source }: { source: string | null }) {
  const settings = useBootstrap().data?.settings;
  const isMoving = settings?.big_picture_motion ?? true;
  const layers = useArtLayers(source);
  if (!source) return null;
  return (
    // Still itself, against the page's own entrance: a backdrop that rises would show its edge.
    <div
      aria-hidden
      data-still-images
      className="pointer-events-none fixed inset-0 -z-10 animate-none overflow-hidden"
    >
      {layers.map((layer) => (
        // The fade and the slow pan are both animations, so each has its own element.
        <div key={layer.id} className="hero-art absolute inset-0">
          <img
            src={layer.source}
            alt=""
            draggable={false}
            className={cx("h-full w-full object-cover", isMoving && "ten-foot-pan")}
          />
        </div>
      ))}
      <div className="absolute inset-0 bg-linear-to-t from-canvas via-canvas/75 to-transparent" />
    </div>
  );
}

function Hero({ focused }: { focused: Focused }) {
  if (focused.kind === "game") return <GameHero game={focused.game} />;
  return <ItemHero item={focused.item} />;
}

/** `entry` names what is shown: another one arrives anew, the same one refreshes in place. */
function HeroFrame({ entry, children }: { entry: string; children: ReactNode }) {
  return (
    <div data-row className="flex min-h-[45vh] flex-col justify-end px-12 pt-12 pb-8">
      <div key={entry} className="hero-words flex flex-col gap-4">
        {children}
      </div>
    </div>
  );
}

/** X plays (or installs) the focused game without opening its page. */
function GameHero({ game }: { game: GameSummary }) {
  const { locale, t } = useI18n();
  const navigate = useNavigate();
  const detail = useGame(game.id);
  const actionRef = useRef<HTMLDivElement>(null);
  const logo = fileUrl(detail.data?.logo_path);
  useGamepadAction("x", t("big-picture-hint-play"), () =>
    actionRef.current?.querySelector<HTMLButtonElement>("button:not([disabled])")?.click(),
  );
  return (
    <HeroFrame entry={game.id}>
      {logo ? (
        <img
          src={logo}
          alt={game.title}
          className="max-h-32 max-w-[40%] object-contain object-left"
        />
      ) : (
        <h1 className="max-w-3xl font-semibold text-4xl text-fg">{game.title}</h1>
      )}
      <p className="text-fg-muted tabular-nums">
        {platformLabel(t, game.platform)}
        {game.playtime_minutes > 0 && ` · ${formatPlaytime(locale, game.playtime_minutes)}`}
      </p>
      <div ref={actionRef} className="flex flex-wrap items-center gap-3">
        {detail.isPending && <Skeleton className="h-12 w-44" />}
        {detail.isError && (
          <QueryError error={detail.error} onRetry={() => void detail.refetch()} />
        )}
        {detail.data && <PlayButton game={detail.data} />}
        <Button
          variant="secondary"
          size="lg"
          icon={Info}
          onClick={() => navigate(`/game/${game.id}`)}
        >
          {t("big-picture-details")}
        </Button>
      </div>
    </HeroFrame>
  );
}

function ItemHero({ item }: { item: DiscoverItem }) {
  const { t } = useI18n();
  const href = itemHref(item);
  return (
    <HeroFrame entry={item.key}>
      <h1 className="max-w-3xl font-semibold text-4xl text-fg">{item.title}</h1>
      {href && (
        <div>
          <Link to={href} className={cx(buttonClasses("secondary", "lg"), "gap-2")}>
            <Info aria-hidden size={18} />
            {t("big-picture-details")}
          </Link>
        </div>
      )}
    </HeroFrame>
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
