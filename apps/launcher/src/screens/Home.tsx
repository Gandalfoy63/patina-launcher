import { Button, buttonClasses, EmptyState } from "@patina/ui";
import { Dices, Gamepad2, RefreshCw, Sparkles, Timer } from "lucide-react";
import { useMemo, useState } from "react";
import { Link } from "react-router";
import { QueryError } from "../components/ErrorMessage";
import { GameRow, GameRowSkeleton } from "../components/GameRow";
import { BacklogRouletteDialog, PlayPickerDialog } from "../components/PlayPicker";
import { useT } from "../i18n/I18nProvider";
import { useGames, useImportLibrary } from "../lib/queries";
import { SHORT_SESSION_MINUTES } from "../lib/sessions";

const ROW_LENGTH = 20;
const SKELETON_ROWS = 3;

export function Home() {
  const t = useT();
  const games = useGames();
  const scan = useImportLibrary();
  const [openDialog, setOpenDialog] = useState<"picker" | "roulette" | null>(null);

  const rows = useMemo(() => {
    const all = games.data ?? [];
    const continuePlaying = all
      .filter((game) => game.is_installed && game.last_played !== null)
      .sort((left, right) => (right.last_played ?? 0) - (left.last_played ?? 0));
    const recentlyAdded = [...all].sort((left, right) => right.added_at - left.added_at);
    const installed = all.filter((game) => game.is_installed);
    const quick = all.filter(
      (game) =>
        game.is_installed &&
        game.average_session_minutes !== null &&
        game.average_session_minutes <= SHORT_SESSION_MINUTES,
    );
    return {
      quick: quick.slice(0, ROW_LENGTH),
      continuePlaying: continuePlaying.slice(0, ROW_LENGTH),
      recentlyAdded: recentlyAdded.slice(0, ROW_LENGTH),
      installed: installed.slice(0, ROW_LENGTH),
    };
  }, [games.data]);

  if (games.isPending) {
    return (
      <div className="flex flex-col gap-10 p-8" aria-busy="true">
        {Array.from({ length: SKELETON_ROWS }, (_, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
          <GameRowSkeleton key={index} />
        ))}
      </div>
    );
  }
  if (games.isError) {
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
      <div className="flex flex-wrap gap-2">
        <Button icon={Sparkles} onClick={() => setOpenDialog("picker")}>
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
      <GameRow
        title={t("home-continue")}
        games={rows.continuePlaying}
        seeAllHref="/library?sort=recent"
      />
      <GameRow
        title={t("home-recent")}
        games={rows.recentlyAdded}
        seeAllHref="/library?sort=added"
      />
      <GameRow
        title={t("home-installed")}
        games={rows.installed}
        seeAllHref="/library?installed=yes"
      />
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
