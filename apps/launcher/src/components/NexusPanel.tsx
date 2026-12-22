import { Badge, Button, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink, LogIn, LogOut, Star } from "lucide-react";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

const NEXUS_SITE = "https://www.nexusmods.com";

/**
 * Nexus Mods for one game: sign in, link the game, and open its mods on the
 * website, whose "Mod manager download" links install into Patina. Hidden
 * in builds without a Nexus client id.
 */
export function NexusPanel({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const refresh = () => client.invalidateQueries({ queryKey: keys.nexusStatus(gameId) });
  const status = useQuery({
    queryKey: keys.nexusStatus(gameId),
    queryFn: () => api.getNexusStatus(gameId),
  });
  const signIn = useMutation({ mutationFn: api.nexusSignIn, onSuccess: refresh });
  const signOut = useMutation({ mutationFn: api.nexusSignOut, onSuccess: refresh });
  const link = useMutation({
    mutationFn: (domain: string) => api.linkNexusGame(gameId, domain),
    onSuccess: refresh,
  });
  if (status.isPending) return <Skeleton className="h-16" />;
  if (status.isError)
    return <QueryError error={status.error} onRetry={() => void status.refetch()} />;
  if (!status.data.is_available) return null;
  const error = signIn.error ?? signOut.error ?? link.error;
  const { account, game, candidates } = status.data;

  return (
    <div className="fade-in flex flex-col gap-3 rounded-md border border-border p-4">
      <div className="flex flex-wrap items-center gap-3">
        <h3 className="font-semibold text-fg">Nexus Mods</h3>
        {account && (
          <span className="reveal-in flex items-center gap-2 text-fg-muted">
            {t("nexus-signed-in-as", { name: account.name })}
            {account.is_premium && (
              <Badge tone="accent" icon={Star}>
                {t("nexus-premium")}
              </Badge>
            )}
          </span>
        )}
        <div className="ml-auto">
          {account ? (
            <Button
              variant="ghost"
              icon={LogOut}
              isLoading={signOut.isPending}
              onClick={() => signOut.mutate()}
            >
              {t("nexus-sign-out")}
            </Button>
          ) : (
            <Button icon={LogIn} isLoading={signIn.isPending} onClick={() => signIn.mutate()}>
              {t("nexus-sign-in")}
            </Button>
          )}
        </div>
      </div>
      {!account && (
        <p className="text-fg-muted">
          <span key={signIn.isPending ? "waiting" : "hint"} className="fade-in">
            {signIn.isPending ? t("nexus-sign-in-waiting") : t("nexus-sign-in-hint")}
          </span>
        </p>
      )}
      {account && game && (
        <div className="reveal-in flex flex-wrap items-center gap-3">
          <p className="flex-1 text-fg-muted">{t("nexus-download-hint")}</p>
          <Button
            variant="secondary"
            icon={ExternalLink}
            onClick={() => void openUrl(`${NEXUS_SITE}/${encodeURIComponent(game.domain)}/mods/`)}
          >
            {t("nexus-open", { game: game.name })}
          </Button>
        </div>
      )}
      {account && !game && candidates.length === 0 && (
        <p className="text-fg-muted">{t("nexus-no-game")}</p>
      )}
      {account && !game && candidates.length > 0 && (
        <div className="reveal-in flex flex-col gap-2">
          <p className="text-fg-muted">{t("nexus-pick-game")}</p>
          <ul className="flex flex-wrap gap-2">
            {candidates.map((candidate) => (
              <li key={candidate.domain}>
                <Button
                  variant="secondary"
                  disabled={link.isPending}
                  onClick={() => link.mutate(candidate.domain)}
                >
                  {candidate.name}
                </Button>
              </li>
            ))}
          </ul>
        </div>
      )}
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}
    </div>
  );
}
