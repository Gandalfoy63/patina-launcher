import type { PendingGame } from "@patina/bindings/PendingGame";
import { Badge, Button } from "@patina/ui";
import { ChevronDown, ChevronUp, LoaderCircle } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes } from "../lib/format";
import { platformLabel } from "../lib/labels";
import { usePendingGames, useSyncDepot } from "../lib/queries";

function percentOf(game: PendingGame): number {
  if (game.size_bytes <= 0) return 0;
  // 100 % would say it is ready.
  return Math.min(99, Math.floor((game.checked_bytes / game.size_bytes) * 100));
}

/**
 * Games of the Depot that cannot be installed yet. An error shows nothing
 * here: the Depot's own status says when it cannot be reached.
 */
export function PendingGames({ className }: { className?: string }) {
  const { t, locale } = useI18n();
  const games = usePendingGames().data;
  const listId = useId();
  const [isOpen, setIsOpen] = useState(false);
  // One left the list: it is ready, so it joins the library now.
  const { mutate: sync } = useSyncDepot();
  const known = useRef<string[]>([]);
  useEffect(() => {
    if (!games) return;
    const ids = new Set(games.map((game) => game.id));
    if (known.current.some((id) => !ids.has(id))) sync();
    known.current = [...ids];
  }, [games, sync]);

  if (!games || games.length === 0) return null;
  return (
    <section className={className}>
      <div className="fade-in rounded-lg border border-border bg-surface">
        <div className="flex flex-wrap items-center gap-3 px-4 py-2">
          <LoaderCircle size={18} className="shrink-0 text-info" aria-hidden />
          <p className="min-w-0 flex-1 basis-64">{t("pending-games", { count: games.length })}</p>
          <Button
            variant="ghost"
            size="sm"
            icon={isOpen ? ChevronUp : ChevronDown}
            aria-expanded={isOpen}
            aria-controls={listId}
            onClick={() => setIsOpen(!isOpen)}
          >
            {t(isOpen ? "action-hide-list" : "action-show-list")}
          </Button>
        </div>
        <ul
          id={listId}
          hidden={!isOpen}
          className="max-h-72 divide-y divide-border overflow-y-auto border-t border-border"
        >
          {games.map((game) => (
            <li key={game.id} className="flex items-center gap-4 px-4 py-2">
              <div className="flex min-w-0 flex-1 flex-col">
                <span className="truncate font-semibold">{game.title}</span>
                <span className="truncate text-fg-muted text-sm tabular-nums">
                  {platformLabel(t, game.platform)} · {formatBytes(locale, game.size_bytes)}
                </span>
              </div>
              <Badge tone="info">
                {t("pending-game", { percent: percentOf(game).toString() })}
              </Badge>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}
