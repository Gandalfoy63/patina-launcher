import { Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { describeError, QueryError } from "../components/ErrorMessage";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";

/** Keeps this game out of presence, the feed and stats on the Depot. */
export function GamePrivacy({ gameId, gameKey }: { gameId: string; gameKey: string }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const me = useQuery({ queryKey: keys.mySocial, queryFn: api.getMySocialProfile });
  const change = useMutation({
    mutationFn: (isHidden: boolean) => api.setGameHidden(gameId, isHidden),
    onSuccess: () => client.invalidateQueries({ queryKey: ["social"] }),
  });
  if (me.isPending) return <Skeleton className="h-12" />;
  if (me.isLoadingError) return <QueryError error={me.error} onRetry={() => void me.refetch()} />;
  const isHidden = me.data.hidden_games.includes(gameKey);
  return (
    <div className="flex flex-col gap-2">
      <Switch
        label={t("game-hide-from-friends")}
        description={t("game-hide-from-friends-hint")}
        checked={change.isPending ? (change.variables ?? isHidden) : isHidden}
        onChange={(checked) => change.mutate(checked)}
      />
      {change.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, change.error)}
        </p>
      )}
    </div>
  );
}
