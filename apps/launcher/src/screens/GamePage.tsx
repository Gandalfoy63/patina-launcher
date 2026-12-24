import type { Completion } from "@patina/bindings/Completion";
import type { GameDetail } from "@patina/bindings/GameDetail";
import type { Store } from "@patina/bindings/Store";
import { Badge, Button, cx, EmptyState, IconButton, Select, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import {
  ArrowLeft,
  CircleCheck,
  Clock,
  Download,
  FolderOpen,
  FolderPlus,
  History,
  Hourglass,
  Link2,
  type LucideIcon,
  Pencil,
  Play,
  RefreshCw,
  SearchX,
  ShieldCheck,
  Square,
  Trash2,
} from "lucide-react";
import { type RefObject, useEffect, useRef, useState } from "react";
import { Link, useNavigate, useParams, useSearchParams } from "react-router";
import { BrandMark, PlatformIcon, RUNNER_MARKS, StoreIcon } from "../components/BrandIcon";
import { MonthlyChart } from "../components/Charts";
import { GameControllerCombos } from "../components/ControllerCombos";
import { ControllerLayoutSection } from "../components/ControllerLayout";
import { FeedbackButtons } from "../components/DiscoverCard";
import { GameDisplayFilter } from "../components/DisplayFilters";
import { EditGameDialog } from "../components/EditGameDialog";
import { EmulatorData } from "../components/EmulatorData";
import { describeError, QueryError } from "../components/ErrorMessage";
import { GameClips } from "../components/GameClips";
import { GameCollectionsDialog } from "../components/GameCollectionsDialog";
import { GameMods } from "../components/GameMods";
import { GamePerformance } from "../components/GamePerformance";
import { GamePlayTogether } from "../components/GamePlayTogether";
import { GameScans } from "../components/GameScans";
import { GameSection } from "../components/GameSection";
import { GameSoundtrack } from "../components/GameSoundtrack";
import { GameSpeedrun } from "../components/GameSpeedrun";
import { GameStorage } from "../components/GameStorage";
import { GameSystemSettings } from "../components/GameSystemSettings";
import { GameVersions } from "../components/GameVersions";
import { useBecameTrue } from "../components/gameMotion";
import { HeroArt } from "../components/HeroArt";
import { LaunchScripts } from "../components/LaunchScripts";
import { Leaderboard } from "../components/Leaderboard";
import { NativePorts } from "../components/NativePorts";
import { OverlayInjection } from "../components/OverlayInjection";
import { PriceHistory } from "../components/PriceHistory";
import { RomPatches } from "../components/RomPatches";
import { SharedSaveStates } from "../components/SharedSaveStates";
import { useI18n } from "../i18n/I18nProvider";
import { useBigPicture } from "../lib/bigPicture";
import { useEntranceOnce } from "../lib/entrances";
import { platformFamily, setFeedbackFamily } from "../lib/feedback";
import { formatBytes, formatDate, formatPlaytime, formatRelativeTime } from "../lib/format";
import { api, fileUrl, PatinaError } from "../lib/ipc";
import { platformLabel, storeLabel } from "../lib/labels";
import {
  keys,
  useBootstrap,
  useDepotStatus,
  useDownloads,
  useGame,
  useLaunchGame,
  useLaunchProgress,
} from "../lib/queries";
import { useLandingFocus } from "../lib/useLandingFocus";
import { GameAchievements } from "./GameAchievements";
import { GameCommunity, GameCompatibility } from "./GameCommunity";
import { EMULATOR_SETTINGS_PATH, GameDependencies } from "./GameDependencies";
import { GamePrivacy } from "./GamePrivacy";
import { GameReviews } from "./GameReviews";
import { GameSaves } from "./GameSaves";
import { GameScreenshots } from "./GameScreenshots";
import { GameSetup } from "./GameSetup";
import { LaunchOptionsForm } from "./LaunchOptionsForm";
import { PlayTogether } from "./PlayTogether";

export function GamePage() {
  const { gameId = "" } = useParams();
  // The open game stays until the next one is there: never an empty page between two.
  const game = useGame(gameId, true);
  const { t } = useI18n();
  const navigate = useNavigate();
  const lastArt = useRef<string | null | undefined>(undefined);

  if (game.isPending) return <GamePageSkeleton />;
  if (game.isLoadingError) {
    if (game.error instanceof PatinaError && game.error.code === "not_found") {
      return (
        <EmptyState
          className="mt-24"
          icon={SearchX}
          title={t("game-missing-title")}
          action={
            <Button variant="secondary" icon={ArrowLeft} onClick={() => navigate("/library")}>
              {t("action-back-to-library")}
            </Button>
          }
        />
      );
    }
    return (
      <div className="p-8">
        <QueryError error={game.error} onRetry={() => void game.refetch()} />
      </div>
    );
  }
  // One page per game: the next one arrives, and nothing of the last one stays.
  return <GameView key={game.data.summary.id} game={game.data} lastArt={lastArt} />;
}

function GameView({
  game,
  lastArt,
}: {
  game: GameDetail;
  /** The art shown before this game's; undefined when the page has just opened. */
  lastArt: RefObject<string | null | undefined>;
}) {
  const { locale, t } = useI18n();
  const navigate = useNavigate();
  const bootstrap = useBootstrap();
  const { summary, stats } = game;
  const actionBarRef = useRef<HTMLDivElement>(null);
  useLandingFocus(actionBarRef, summary.id);
  const pageRef = useRef<HTMLElement>(null);
  const hero = fileUrl(summary.hero_path ?? summary.header_path);
  const [previousArt] = useState(lastArt.current);
  useEffect(() => {
    lastArt.current = hero;
  }, [lastArt, hero]);
  useEntranceOnce(pageRef, `game:${summary.id}`, { isContinued: previousArt !== undefined });
  const logo = fileUrl(game.logo_path);
  const isLinux = bootstrap.data?.platform === "linux";
  const isSteam = summary.stores.includes("steam");
  const installedSource = game.sources.find((source) => source.is_installed && source.install_path);
  // Store launches (steam://) ignore Patina's arguments and runner, so the form only shows when Patina starts the game.
  const isEmulated = game.sources.some((source) => source.launch_kind === "rom");
  // Store apps move their own games; Patina moves and archives what it laid out.
  const isLaidOutByPatina = game.sources.some(
    (source) => source.install_path && (source.store === "manual" || source.store === "depot"),
  );
  const isLaunchedByPatina =
    isEmulated || game.sources.some((source) => source.launch_kind === "executable");
  const verifiedName = game.sources.find((source) => source.verified_name)?.verified_name;
  const isDepotLinked = useDepotStatus().data?.is_linked ?? false;
  // An event's start notification opens the hosting dialog: ?together=1.
  const [params] = useSearchParams();
  // In Big Picture the accent follows the console.
  const isBigPicture = useBigPicture().data?.is_on ?? false;
  const [openDialog, setOpenDialog] = useState<"edit" | "collections" | null>(null);
  const isChild =
    bootstrap.data?.profiles.find((profile) => profile.id === bootstrap.data?.active_profile_id)
      ?.is_child ?? false;
  const family = isBigPicture ? platformFamily(summary.platform) : undefined;
  useEffect(() => {
    setFeedbackFamily(family);
    return () => setFeedbackFamily(undefined);
  }, [family]);

  return (
    <article ref={pageRef} data-platform-family={family} className="game-page">
      <header
        className={cx(
          "game-hero relative flex items-end overflow-hidden bg-surface",
          hero ? "min-h-96" : "min-h-40",
        )}
      >
        {hero && <HeroArt src={hero} previous={previousArt ?? null} />}
        <div className="relative flex w-full flex-col gap-4 px-8 pt-6 pb-6">
          <Button
            variant="ghost"
            size="sm"
            icon={ArrowLeft}
            className="absolute top-4 left-6"
            onClick={() => navigate(-1)}
          >
            {t("action-back")}
          </Button>
          {logo ? (
            <img
              src={logo}
              alt={summary.title}
              className="mt-12 max-h-32 max-w-md self-start object-contain object-left"
            />
          ) : (
            <h1 className="mt-12 font-semibold text-4xl text-fg">{summary.title}</h1>
          )}
        </div>
      </header>

      {/* Steam's action bar: the primary action, then the numbers that matter at a glance. */}
      <div
        ref={actionBarRef}
        className="flex flex-wrap items-center gap-x-8 gap-y-4 border-border border-y bg-surface/80 px-8 py-4"
      >
        <PlayButton game={game} />
        {game.depot_update && game.summary.is_installed && !game.is_running && (
          <UpdateButton game={game} />
        )}
        <BarStat
          icon={Clock}
          label={t("stat-last-played")}
          value={
            summary.last_played
              ? formatRelativeTime(locale, summary.last_played)
              : t("game-never-played")
          }
        />
        <BarStat
          icon={Hourglass}
          label={t("stat-playtime")}
          value={formatPlaytime(locale, summary.playtime_minutes)}
        />
        <GameTasteControls gameId={summary.id} />
        <Button variant="ghost" icon={FolderPlus} onClick={() => setOpenDialog("collections")}>
          {t("action-collections")}
        </Button>
        {!isChild && (
          <Button variant="ghost" icon={Pencil} onClick={() => setOpenDialog("edit")}>
            {t("action-edit")}
          </Button>
        )}
        <div className="ml-auto flex flex-wrap items-center gap-2">
          <Badge leading={<PlatformIcon platform={summary.platform} size={12} />}>
            {platformLabel(t, summary.platform)}
          </Badge>
          {summary.stores.map((store) => (
            <Badge key={store} leading={<StoreIcon store={store} size={12} />}>
              {storeLabel(t, store)}
            </Badge>
          ))}
          {summary.is_installed && (
            <Badge tone="success" icon={CircleCheck} className="land-in">
              {t("game-installed")}
            </Badge>
          )}
          {verifiedName && (
            <Badge tone="success" icon={ShieldCheck}>
              {t("game-verified")}
            </Badge>
          )}
          {isLinux && isSteam && <ProtonDbBadge gameId={summary.id} />}
        </div>
      </div>

      {openDialog === "edit" && (
        <EditGameDialog game={game} isOpen onClose={() => setOpenDialog(null)} />
      )}
      <GameCollectionsDialog
        gameId={summary.id}
        isOpen={openDialog === "collections"}
        onClose={() => setOpenDialog(null)}
      />

      <div className="game-body grid gap-10 px-8 py-8 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <div className="game-sections list-in flex min-w-0 flex-col gap-10">
          <section aria-labelledby="about-heading">
            <h2 id="about-heading" className="mb-4 font-semibold text-fg text-lg">
              {t("section-about")}
            </h2>
            <p className="max-w-prose whitespace-pre-line text-fg-muted">
              {game.description ?? t("game-no-description")}
            </p>
            {summary.genres.length + game.tags.length > 0 && (
              <ul className="mt-4 flex flex-wrap gap-2" aria-label={t("game-tags")}>
                {[...summary.genres, ...game.tags].map((tag) => (
                  <li key={tag}>
                    <Badge>{tag}</Badge>
                  </li>
                ))}
              </ul>
            )}
          </section>

          <GamePlayTogether game={game} />

          {summary.platform === "pc" && (
            <PriceHistory
              queryKey={keys.gamePrices(summary.id)}
              load={() => api.getGamePrices(summary.id)}
            />
          )}

          <GameHistory gameId={summary.id} />

          <section aria-labelledby="achievements-heading">
            <h2 id="achievements-heading" className="mb-4 font-semibold text-fg text-lg">
              {t("section-achievements")}
            </h2>
            <GameAchievements gameId={summary.id} />
          </section>

          <section aria-labelledby="screenshots-heading">
            <h2 id="screenshots-heading" className="mb-4 font-semibold text-fg text-lg">
              {t("section-screenshots")}
            </h2>
            <GameScreenshots gameId={summary.id} />
          </section>

          <GameSection id="clips" gameId={summary.id} title={t("section-clips")}>
            <GameClips gameId={summary.id} />
          </GameSection>

          {isLaunchedByPatina && (
            <GameSection id="launch" gameId={summary.id} title={t("section-launch-options")}>
              <LaunchOptionsForm game={game} isLinux={isLinux} isEmulated={isEmulated} />
              <div className="mt-6">
                <LaunchScripts gameId={summary.id} />
              </div>
              {isEmulated && (
                <section aria-labelledby="game-combos-heading" className="mt-6 flex flex-col gap-3">
                  <h3 id="game-combos-heading" className="font-semibold text-fg">
                    {t("combo-title")}
                  </h3>
                  <GameControllerCombos gameId={summary.id} />
                </section>
              )}
              {summary.platform === "pc" && (
                <div className="mt-6">
                  <OverlayInjection gameId={summary.id} />
                </div>
              )}
            </GameSection>
          )}

          {isEmulated && (
            <GameSection id="rom-patches" gameId={summary.id} title={t("section-rom-patches")}>
              <div className="flex flex-col gap-6">
                <GameDisplayFilter gameId={game.summary.id} />
                <RomPatches gameId={game.summary.id} />
              </div>
            </GameSection>
          )}

          {isEmulated && <NativePorts gameId={game.summary.id} />}

          {isEmulated && (
            <GameSection id="scans" gameId={summary.id} title={t("section-scans")}>
              <GameScans gameId={game.summary.id} />
            </GameSection>
          )}

          {isEmulated && (
            <GameSection id="save-states" gameId={summary.id} title={t("section-save-states")}>
              <SharedSaveStates gameId={game.summary.id} />
            </GameSection>
          )}

          {summary.is_installed && (
            <GameSection id="speedrun" gameId={summary.id} title={t("section-speedrun")}>
              <GameSpeedrun gameId={summary.id} />
            </GameSection>
          )}

          {(summary.is_installed || summary.stores.includes("depot")) && (
            <GameSection id="soundtrack" gameId={summary.id} title={t("section-soundtrack")}>
              <GameSoundtrack gameId={summary.id} />
            </GameSection>
          )}

          {summary.is_installed && (
            <GameSection id="system" gameId={summary.id} title={t("section-system")}>
              <GameSystemSettings gameId={summary.id} />
            </GameSection>
          )}

          {isLaidOutByPatina && (
            <GameSection id="storage" gameId={summary.id} title={t("section-storage")}>
              <GameStorage gameId={game.summary.id} />
            </GameSection>
          )}

          {isLaunchedByPatina && (
            <GameSection id="versions" gameId={summary.id} title={t("section-versions")}>
              <GameVersions game={game} />
            </GameSection>
          )}

          {isLaunchedByPatina && (
            <GameSection id="controller" gameId={summary.id} title={t("section-controller")}>
              <ControllerLayoutSection gameId={summary.id} gameKey={summary.game_key} />
            </GameSection>
          )}

          {(summary.platform === "pc" || isEmulated) && installedSource && (
            <GameSection id="mods" gameId={summary.id} title={t("section-mods")}>
              <GameMods gameId={summary.id} gameKey={summary.game_key} />
            </GameSection>
          )}

          {isLaunchedByPatina && installedSource && (
            <GameSection id="performance" gameId={summary.id} title={t("section-performance")}>
              <GamePerformance gameId={summary.id} gameKey={summary.game_key} />
            </GameSection>
          )}

          {isEmulated && installedSource && (
            <GameSection id="emulator-data" gameId={summary.id} title={t("section-emulator-data")}>
              <EmulatorData gameId={summary.id} />
            </GameSection>
          )}

          {((summary.platform === "pc" && installedSource) || isEmulated) && (
            <GameSection id="saves" gameId={summary.id} title={t("section-saves")}>
              <GameSaves gameId={summary.id} />
            </GameSection>
          )}

          {isDepotLinked && (
            <GameSection
              id="together"
              gameId={summary.id}
              title={t("section-play-together")}
              isEager={params.get("together") === "1"}
            >
              <PlayTogether game={summary} isInitiallyOpen={params.get("together") === "1"} />
            </GameSection>
          )}

          {isDepotLinked && (
            <GameSection id="leaderboard" gameId={summary.id} title={t("section-leaderboard")}>
              <Leaderboard
                queryKey={keys.gameLeaderboard(summary.id)}
                load={(metric, period) => api.getGameLeaderboard(summary.id, metric, period)}
              />
            </GameSection>
          )}

          {isDepotLinked && (
            <GameSection id="reviews" gameId={summary.id} title={t("section-reviews")}>
              <GameReviews game={summary} />
            </GameSection>
          )}

          {isDepotLinked && (
            <GameSection id="game-privacy" gameId={summary.id} title={t("section-privacy")}>
              <GamePrivacy gameId={summary.id} gameKey={summary.game_key} />
            </GameSection>
          )}

          {isEmulated && (
            <GameSection id="compatibility" gameId={summary.id} title={t("section-compatibility")}>
              <GameCompatibility game={summary} />
            </GameSection>
          )}

          <GameSection id="community" gameId={summary.id} title={t("section-community")}>
            <GameCommunity game={summary} />
          </GameSection>

          {isEmulated && (
            <GameSection id="dependencies" gameId={summary.id} title={t("section-dependencies")}>
              <GameDependencies game={game} />
            </GameSection>
          )}
        </div>

        <aside className="list-in flex min-w-0 flex-col gap-8">
          <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-6 gap-y-3">
            {game.developer && <Detail label={t("game-developer")} value={game.developer} />}
            {game.publisher && <Detail label={t("game-publisher")} value={game.publisher} />}
            {summary.release_year && (
              <Detail label={t("game-released")} value={String(summary.release_year)} />
            )}
            {summary.size_bytes && (
              <Detail label={t("game-size")} value={formatBytes(locale, summary.size_bytes)} />
            )}
            <Detail label={t("game-added")} value={formatDate(locale, summary.added_at)} />
            <Detail label={t("stat-sessions")} value={String(stats.session_count)} />
            {stats.session_count > 0 && (
              <Detail
                label={t("stat-average-session")}
                value={formatPlaytime(locale, stats.average_session_minutes)}
              />
            )}
            {stats.first_played && (
              <Detail
                label={t("stat-first-played")}
                value={formatDate(locale, stats.first_played)}
              />
            )}
          </dl>

          <section aria-labelledby="sources-heading">
            <h2 id="sources-heading" className="mb-3 font-semibold text-fg">
              {t("section-sources")}
            </h2>
            <ul className="flex flex-col gap-2">
              {game.sources.map((source) => (
                <li key={source.id} className="rounded-md border border-border bg-surface p-3">
                  <div className="flex items-center justify-between gap-3">
                    <span className="flex items-center gap-2 text-fg">
                      <StoreIcon store={source.store} />
                      {storeLabel(t, source.store)}
                    </span>
                    <Badge
                      key={source.is_installed ? "installed" : "missing"}
                      tone={source.is_installed ? "success" : "neutral"}
                      className="land-in"
                    >
                      {source.is_installed ? t("game-installed") : t("game-not-installed")}
                    </Badge>
                  </div>
                  {source.version && (
                    <p className="mt-1 text-fg-subtle text-xs">
                      {t("source-version", { version: source.version })}
                    </p>
                  )}
                  {(source.file_format || source.serial) && (
                    <p className="mt-1 text-fg-subtle text-xs">
                      {[source.file_format?.toUpperCase(), source.serial]
                        .filter(Boolean)
                        .join(" · ")}
                    </p>
                  )}
                  {source.verified_name && (
                    <p className="mt-1 flex items-center gap-1 text-success text-xs">
                      <ShieldCheck aria-hidden size={12} />
                      <span className="truncate">
                        {t("source-verified", { name: source.verified_name })}
                      </span>
                    </p>
                  )}
                </li>
              ))}
            </ul>
          </section>

          <div className="flex flex-wrap gap-2">
            {installedSource?.install_path && (
              <Button
                variant="secondary"
                size="sm"
                icon={FolderOpen}
                onClick={() => void revealItemInDir(installedSource.install_path ?? "")}
              >
                {t("action-show-folder")}
              </Button>
            )}
            <ShortcutButton key={summary.id} gameId={summary.id} />
          </div>
        </aside>
      </div>
    </article>
  );
}

/**
 * Install turns into Downloading, then Play: the old button leaves the page
 * with focus on it. The new one takes focus back, so arrows keep working.
 */
function useFocusWhenLost(ref: RefObject<HTMLElement | null>, state: string) {
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs again each time the action changes
  useEffect(() => {
    if (!document.activeElement || document.activeElement === document.body) ref.current?.focus();
  }, [ref, state]);
}

const NEEDS_EMULATOR_SETUP = new Set<string>(["emulator_missing", "system_files_missing"]);

/** Resume: an emulated game from the state its emulator saved on quit. */
function ResumeButton({ game }: { game: GameDetail }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const gameId = game.summary.id;
  const isEmulated = game.sources.some((source) => source.launch_kind === "rom");
  const status = useQuery({
    queryKey: keys.quickResume(gameId),
    queryFn: () => api.getQuickResume(gameId),
    enabled: isEmulated,
  });
  const resume = useMutation({
    mutationFn: () => api.resumeGame(gameId),
    onSettled: () => client.invalidateQueries({ queryKey: keys.game(gameId) }),
  });
  const forget = useMutation({
    mutationFn: () => api.deleteQuickResume(gameId),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.quickResume(gameId) }),
  });
  const savedAt = status.data?.saved_at ?? null;
  if (!status.data?.is_supported || savedAt === null) return null;
  return (
    <>
      <Button
        size="lg"
        variant="secondary"
        icon={History}
        className="reveal-in"
        isLoading={resume.isPending}
        onClick={() => resume.mutate()}
      >
        {t("action-resume")}
      </Button>
      <span className="reveal-in text-fg-muted text-sm">
        {t("quick-resume-saved", { when: formatRelativeTime(locale, savedAt) })}
      </span>
      <IconButton
        icon={Trash2}
        variant="ghost"
        className="reveal-in"
        label={t("quick-resume-delete")}
        isLoading={forget.isPending}
        onClick={() => forget.mutate()}
      />
      {(resume.isError || forget.isError) && (
        <p role="alert" className="reveal-in order-last basis-full text-danger">
          {describeError(t, resume.error ?? forget.error)}
        </p>
      )}
    </>
  );
}

/** `asksLate`: setup, which reads the game's folder, is only looked at once Play is pressed. */
export function PlayButton({ game, asksLate = false }: { game: GameDetail; asksLate?: boolean }) {
  const { t } = useI18n();
  const launch = useLaunchGame();
  const gameId = game.summary.id;
  const isOpening = useLaunchProgress()?.game_id === gameId;
  const [stopError, setStopError] = useState<string | null>(null);
  const playRef = useRef<HTMLButtonElement>(null);
  // Play takes focus back when the Update button beside it goes away.
  useFocusWhenLost(
    playRef,
    `${game.is_running ? "running" : "play"}:${game.depot_update ? "update" : "current"}`,
  );
  const [isSetupOpen, setIsSetupOpen] = useState(false);
  // Asked at each Play: setup is needed once, before the first launch.
  const setup = useQuery({
    queryKey: keys.setupPlan(gameId),
    queryFn: () => api.getSetupPlan(gameId),
    enabled: game.summary.is_installed && !asksLate,
  });
  const client = useQueryClient();
  const [isChecking, setIsChecking] = useState(false);
  // Only a Depot download shows the grey Downloading button that Play takes over from.
  const hasJustInstalled =
    useBecameTrue(game.summary.is_installed, gameId) &&
    game.sources.some((source) => source.store === "depot");
  const play = async () => {
    let plan = setup.data;
    // The check takes a moment on each page: the button only shows it to
    // someone who pressed Play before the answer, instead of always blinking.
    if (asksLate || setup.isPending) {
      setIsChecking(true);
      plan = await client
        .fetchQuery({
          queryKey: keys.setupPlan(gameId),
          queryFn: () => api.getSetupPlan(gameId),
          // Setup may be done since, or needed now.
          staleTime: 0,
        })
        // Without an answer the game starts as it is; launching reports its own errors.
        .catch(() => null);
      setIsChecking(false);
    }
    if (plan) {
      setIsSetupOpen(true);
      return;
    }
    launch.mutate(gameId);
  };

  if (!game.summary.is_installed) {
    const depotSource = game.sources.find((source) => source.store === "depot");
    if (depotSource) return <InstallButton depotGameId={depotSource.external_id} />;
    const storeSource = game.sources.find((source) => STORE_INSTALLS.has(source.store));
    if (storeSource) return <StoreInstallButton gameId={gameId} store={storeSource.store} />;
    return (
      <Button size="lg" icon={Play} disabled className="min-w-44">
        {t("game-not-installed")}
      </Button>
    );
  }
  const isRunning = game.is_running;
  const stop = () => api.stopGame(gameId).catch((error) => setStopError(describeError(t, error)));
  // Play and Stop are one button, so its colour turns and its size holds.
  const button = (
    <div className="flex items-center gap-3">
      <Button
        ref={playRef}
        variant={isRunning ? "secondary" : "primary"}
        size="lg"
        icon={isRunning ? Square : Play}
        isLoading={!isRunning && (launch.isPending || isChecking)}
        className={cx("icon-land min-w-44", hasJustInstalled && "fade-from-surface")}
        onClick={() => void (isRunning ? stop() : play())}
      >
        <span key={isRunning ? "stop" : "play"} className="swap-in">
          {isRunning ? t("action-stop") : t("action-play")}
        </span>
      </Button>
      {isRunning && (
        <span className="reveal-in text-fg-muted" aria-live="polite">
          {stopError ?? t(isOpening ? "game-opening" : "game-running")}
        </span>
      )}
    </div>
  );
  if (isRunning) return <>{button}</>;
  // The error takes a row of its own at the end of the wrapping action bar.
  return (
    <>
      {button}
      <ResumeButton game={game} />
      {setup.data && (
        <GameSetup
          gameId={gameId}
          plan={setup.data}
          isOpen={isSetupOpen}
          onClose={() => setIsSetupOpen(false)}
          onFinished={() => {
            setIsSetupOpen(false);
            // Known now: nothing asks again by itself where setup is asked late.
            client.setQueryData(keys.setupPlan(gameId), null);
            launch.mutate(gameId);
          }}
        />
      )}
      {launch.isError && (
        <p
          role="alert"
          className="reveal-in order-last flex basis-full items-center gap-3 text-danger"
        >
          {describeError(t, launch.error)}
          {launch.error instanceof PatinaError && NEEDS_EMULATOR_SETUP.has(launch.error.code) && (
            <Link to={EMULATOR_SETTINGS_PATH} className="text-accent underline">
              {t("action-open-emulator-settings")}
            </Link>
          )}
        </p>
      )}
    </>
  );
}

const ACTIVE_DOWNLOAD = new Set(["queued", "downloading", "paused", "verifying", "installing"]);
/** Stores whose own app can install a game the user owns there. */
const STORE_INSTALLS = new Set<Store>(["steam", "gog", "epic", "itch", "amazon"]);

/** Hands the install to the store's app (Steam, Heroic, itch); the next
 * library scan picks the game up. */
function StoreInstallButton({ gameId, store }: { gameId: string; store: Store }) {
  const { t } = useI18n();
  const install = useMutation({ mutationFn: () => api.installFromStore(gameId) });
  return (
    <>
      <Button
        variant="primary"
        size="lg"
        icon={Download}
        className="min-w-44"
        isLoading={install.isPending}
        onClick={() => install.mutate()}
      >
        {t(`action-install-with-${store}`)}
      </Button>
      <span className="text-fg-muted" aria-live="polite">
        <span key={install.isSuccess ? "opened" : "owned"} className="fade-in">
          {install.isSuccess ? t("game-install-opened") : t("game-owned-not-installed")}
        </span>
      </span>
      {install.isError && (
        <p role="alert" className="reveal-in order-last basis-full text-danger">
          {describeError(t, install.error)}
        </p>
      )}
    </>
  );
}

/** Downloads a Depot game; a double click never queues it twice. */
function InstallButton({ depotGameId }: { depotGameId: string }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const downloads = useDownloads();
  const actionRef = useRef<HTMLAnchorElement & HTMLButtonElement>(null);
  const install = useMutation({
    mutationFn: () => api.startDownload(depotGameId),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.downloads }),
  });
  const active = downloads.data?.find(
    (item) => item.depot_game_id === depotGameId && ACTIVE_DOWNLOAD.has(item.status),
  );
  useFocusWhenLost(actionRef, active?.status ?? "none");
  if (active) {
    return (
      <Link
        ref={actionRef}
        to="/downloads"
        className={cx(
          "icon-land inline-flex h-12 min-w-44 items-center justify-center gap-3 rounded-md border border-border bg-surface-raised px-5 text-fg outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus",
          install.isSuccess && "fade-from-play",
        )}
      >
        <Download aria-hidden size={20} />
        <span key={active.status === "paused" ? "paused" : "active"} className="swap-in">
          {active.status === "paused" ? t("download-paused") : t("game-downloading")}
        </span>
      </Link>
    );
  }
  return (
    <>
      <Button
        ref={actionRef}
        variant="primary"
        size="lg"
        icon={Download}
        className="min-w-44"
        isLoading={install.isPending || downloads.isPending}
        onClick={() => install.mutate()}
      >
        {t("action-install")}
      </Button>
      {install.isError && (
        <p
          role="alert"
          className="reveal-in order-last flex basis-full items-center gap-3 text-danger"
        >
          {describeError(t, install.error)}
        </p>
      )}
    </>
  );
}

/** A newer build on the Depot: the version change and download size, then **Update**. */
function UpdateButton({ game }: { game: GameDetail }) {
  const { t, locale } = useI18n();
  const client = useQueryClient();
  const downloads = useDownloads();
  const actionRef = useRef<HTMLAnchorElement & HTMLButtonElement>(null);
  const depotGameId = game.sources.find(
    (source) => source.store === "depot" && source.is_installed,
  )?.external_id;
  const update = useMutation({
    mutationFn: () => api.updateGame(game.summary.id),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.downloads }),
  });
  const active = downloads.data?.find(
    (item) => item.depot_game_id === depotGameId && ACTIVE_DOWNLOAD.has(item.status),
  );
  useFocusWhenLost(actionRef, active?.status ?? "none");
  const change = game.depot_update;
  if (!change) return null;
  const versions =
    change.from_version && change.to_version
      ? t("game-update-versions", { from: change.from_version, to: change.to_version })
      : t("game-update-new-build");

  return (
    <div className="flex items-center gap-3">
      {active ? (
        <Link
          ref={actionRef}
          to="/downloads"
          className="icon-land inline-flex h-12 min-w-44 items-center justify-center gap-3 rounded-md border border-border bg-surface-raised px-5 text-fg outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus"
        >
          <RefreshCw aria-hidden size={20} />
          <span key={active.status === "paused" ? "paused" : "active"} className="swap-in">
            {active.status === "paused" ? t("download-paused") : t("game-updating")}
          </span>
        </Link>
      ) : (
        <Button
          ref={actionRef}
          variant="secondary"
          size="lg"
          icon={RefreshCw}
          className="min-w-44"
          isLoading={update.isPending || downloads.isPending}
          onClick={() => update.mutate()}
        >
          {t("action-update")}
        </Button>
      )}
      <div className="flex flex-col">
        <span className="text-fg text-sm">{versions}</span>
        <span className="text-fg-muted text-xs tabular-nums">
          {t("game-update-size", { size: formatBytes(locale, change.size_bytes) })}
        </span>
      </div>
      {update.isError && (
        <p
          role="alert"
          className="reveal-in order-last flex basis-full items-center gap-3 text-danger"
        >
          {describeError(t, update.error)}
        </p>
      )}
    </div>
  );
}

function ProtonDbBadge({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const protonDb = useQuery({
    queryKey: keys.protonDb(gameId),
    queryFn: () => api.getProtonDb(gameId),
    staleTime: Number.POSITIVE_INFINITY,
  });
  if (!protonDb.data) return null;
  const tone = {
    platinum: "success",
    gold: "success",
    silver: "warning",
    bronze: "warning",
    borked: "danger",
  } as const;
  const tier = protonDb.data.tier as keyof typeof tone;
  return (
    <Badge
      tone={tone[tier] ?? "neutral"}
      className="land-in"
      leading={<BrandMark mark={RUNNER_MARKS.protondb} size={12} />}
    >
      {t("protondb-tier", { tier: t(`protondb-${protonDb.data.tier}`) })}
    </Badge>
  );
}

function ShortcutButton({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const [status, setStatus] = useState<string | null>(null);
  const [isWorking, setIsWorking] = useState(false);
  const create = async () => {
    setIsWorking(true);
    try {
      await api.createShortcut(gameId);
      setStatus(t("shortcut-created"));
    } catch (error) {
      setStatus(describeError(t, error));
    } finally {
      setIsWorking(false);
    }
  };
  return (
    <div className="flex items-center gap-3">
      <Button
        variant="secondary"
        size="sm"
        icon={Link2}
        isLoading={isWorking}
        onClick={() => void create()}
      >
        {t("action-create-shortcut")}
      </Button>
      <span className="text-fg-muted text-xs" aria-live="polite">
        {status && (
          <span key={status} className="reveal-in inline-block">
            {status}
          </span>
        )}
      </span>
    </div>
  );
}

export function BarStat({
  icon: Icon,
  label,
  value,
}: {
  icon: LucideIcon;
  label: string;
  value: string;
}) {
  return (
    <div className="flex items-center gap-3">
      <Icon aria-hidden size={20} className="text-fg-subtle" />
      <div>
        <p className="text-fg-subtle text-xs">{label}</p>
        <p className="font-semibold text-fg tabular-nums">{value}</p>
      </div>
    </div>
  );
}

export function Detail({ label, value }: { label: string; value: string }) {
  return (
    <>
      <dt className="text-fg-subtle">{label}</dt>
      <dd className="break-words text-fg">{value}</dd>
    </>
  );
}

function GamePageSkeleton() {
  return (
    // The page's own measures: hero, action bar, columns.
    <div aria-busy="true" className="game-waiting">
      <Skeleton className="h-96 w-full rounded-none" />
      <div className="flex items-center gap-8 px-8 py-4">
        <Skeleton className="h-12 w-44" />
        <Skeleton className="h-10 w-32" />
        <Skeleton className="h-10 w-32" />
      </div>
      <div className="grid gap-10 px-8 py-8 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <Skeleton className="h-56" />
        <Skeleton className="h-56" />
      </div>
    </div>
  );
}

const COMPLETIONS: Completion[] = ["backlog", "playing", "beaten", "abandoned"];

/** Completion status and thumbs, which feed the taste profile. */
function GameTasteControls({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const itemKey = `game:${gameId}`;
  const completion = useQuery({
    queryKey: keys.completion(gameId),
    queryFn: () => api.getCompletion(gameId),
  });
  const feedback = useQuery({
    queryKey: keys.feedback(itemKey),
    queryFn: () => api.getFeedback(itemKey),
  });
  const setCompletion = useMutation({
    mutationFn: (value: Completion | null) => api.setCompletion(gameId, value),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: keys.completion(gameId) });
      void client.invalidateQueries({ queryKey: keys.stats });
    },
  });
  if (completion.isPending || feedback.isPending) {
    return <Skeleton className="h-10 w-56" />;
  }
  if (completion.isLoadingError || feedback.isLoadingError) {
    return (
      <p role="alert" className="text-danger text-sm">
        {describeError(t, completion.error ?? feedback.error)}
      </p>
    );
  }
  return (
    <div className="fade-in flex items-center gap-3">
      <Select
        aria-label={t("completion-label")}
        value={completion.data ?? ""}
        onChange={(value) => {
          // Not disabled while saving: that would take focus away from the menu.
          if (setCompletion.isPending) return;
          setCompletion.mutate(value === "" ? null : (value as Completion));
        }}
        options={[
          { value: "", label: t("completion-none") },
          ...COMPLETIONS.map((value) => ({ value, label: t(`completion-${value}`) })),
        ]}
      />
      <FeedbackButtons itemKey={itemKey} current={feedback.data} />
      {setCompletion.isError && (
        <p role="alert" className="text-danger text-sm">
          {describeError(t, setCompletion.error)}
        </p>
      )}
    </div>
  );
}

function GameHistory({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const history = useQuery({
    queryKey: keys.gameHistory(gameId),
    queryFn: () => api.getGameHistory(gameId),
  });
  if (history.isPending) return <Skeleton className="h-56 w-full" />;
  if (history.isLoadingError) {
    return <QueryError error={history.error} onRetry={() => void history.refetch()} />;
  }
  return (
    <MonthlyChart
      title={t("game-history")}
      months={history.data}
      emptyText={t("game-history-empty")}
    />
  );
}
