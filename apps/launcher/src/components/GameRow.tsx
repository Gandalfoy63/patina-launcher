import type { GameSummary } from "@patina/bindings/GameSummary";
import { CardRow, CardRowSkeleton } from "./CardRow";
import { GameCard } from "./GameCard";

type GameRowProps = { title: string; games: GameSummary[]; seeAllHref?: string };

/** A row of games from the library. */
export function GameRow({ title, games, seeAllHref }: GameRowProps) {
  return (
    <CardRow
      title={title}
      items={games}
      getKey={(game) => game.id}
      renderItem={(game) => <GameCard game={game} />}
      seeAllHref={seeAllHref}
    />
  );
}

export const GameRowSkeleton = CardRowSkeleton;
