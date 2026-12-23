import type { GameInvite } from "@patina/bindings/GameInvite";
import { Button, glideList } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Play, X } from "lucide-react";
import { useI18n } from "../i18n/I18nProvider";
import { formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys, useGames } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

/** Invites waiting for this person, above the feed. Nothing shows without one. */
export function Invites() {
  const invites = useQuery({ queryKey: keys.invites, queryFn: api.getInvites });
  if (invites.isPending) return null;
  if (invites.isLoadingError) {
    return <QueryError error={invites.error} onRetry={() => void invites.refetch()} />;
  }
  if (invites.data.length === 0) return null;
  return (
    <ul ref={glideList} className="list-in relative flex flex-col gap-2">
      {invites.data.map((invite) => (
        <InviteRow key={invite.id} invite={invite} />
      ))}
    </ul>
  );
}

function InviteRow({ invite }: { invite: GameInvite }) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const games = useGames();
  // Busy until the list is up to date: then the invite leaves and the others close the gap.
  const refresh = () => client.invalidateQueries({ queryKey: keys.invites });
  const accept = useMutation({ mutationFn: () => api.acceptInvite(invite.id), onSuccess: refresh });
  const decline = useMutation({
    mutationFn: () => api.declineInvite(invite.id),
    onSuccess: refresh,
  });
  const isInLibrary = games.data?.some((game) => game.game_key === invite.game.game_key) ?? false;
  const error = accept.error ?? decline.error;
  return (
    <li className="flex flex-wrap items-center gap-3 rounded-lg border border-accent bg-surface p-4">
      <div className="min-w-0 flex-1">
        <p className="text-fg">
          {invite.netplay
            ? t("invite-netplay", { name: invite.from.display_name, title: invite.game.title })
            : t("invite-plain", { name: invite.from.display_name, title: invite.game.title })}
        </p>
        <p className="text-fg-subtle text-sm">
          {isInLibrary ? formatRelativeTime(locale, invite.created_at) : t("invite-not-in-library")}
        </p>
      </div>
      <Button
        variant="primary"
        icon={Play}
        isLoading={accept.isPending}
        disabled={!isInLibrary}
        onClick={() => accept.mutate()}
      >
        {invite.netplay ? t("invite-join") : t("invite-play")}
      </Button>
      <Button
        variant="ghost"
        icon={X}
        isLoading={decline.isPending}
        onClick={() => decline.mutate()}
      >
        {t("invite-decline")}
      </Button>
      {error && (
        <p role="alert" className="reveal-in basis-full text-danger">
          {describeError(t, error)}
        </p>
      )}
    </li>
  );
}
