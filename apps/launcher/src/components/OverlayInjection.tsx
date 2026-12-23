import type { AntiCheat } from "@patina/bindings/AntiCheat";
import { Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ShieldAlert } from "lucide-react";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

const ANTI_CHEAT_NAMES: Record<AntiCheat, string> = {
  easy_anti_cheat: "Easy Anti-Cheat",
  battl_eye: "BattlEye",
  ea_anti_cheat: "EA Anti-Cheat",
  punk_buster: "PunkBuster",
  xigncode: "XIGNCODE3",
  game_guard: "nProtect GameGuard",
  anti_cheat_expert: "Anti-Cheat Expert",
  mihoyo_protect: "mhyprot",
  valve_anti_cheat: "Valve Anti-Cheat",
};

/**
 * Opting a game in to the overlay drawn inside it, for exclusive fullscreen
 * on Windows. Shown only where Patina ships the overlay library; never
 * offered for a game with anti-cheat.
 */
export function OverlayInjection({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const support = useQuery({
    queryKey: keys.overlaySupport(gameId),
    queryFn: () => api.getOverlaySupport(gameId),
  });
  const change = useMutation({
    mutationFn: (isOptedIn: boolean) => api.setOverlayInjection(gameId, isOptedIn),
    onSettled: () => client.invalidateQueries({ queryKey: keys.overlaySupport(gameId) }),
  });
  if (support.isPending) return <Skeleton className="h-12" />;
  if (support.isLoadingError) {
    return <QueryError error={support.error} onRetry={() => void support.refetch()} />;
  }
  if (!support.data.can_inject) return null;
  const antiCheat = support.data.anti_cheat;
  return (
    <div className="flex flex-col gap-2">
      <Switch
        label={t("overlay-injection")}
        description={t("overlay-injection-hint")}
        checked={support.data.is_opted_in && antiCheat === null}
        disabled={antiCheat !== null || change.isPending}
        onChange={(checked) => change.mutate(checked)}
      />
      {antiCheat !== null && (
        <p className="flex items-start gap-2 text-fg-muted">
          <ShieldAlert aria-hidden size={16} className="mt-0.5 shrink-0 text-warning" />
          {t("overlay-injection-anti-cheat", { name: ANTI_CHEAT_NAMES[antiCheat] })}
        </p>
      )}
      {change.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, change.error)}
        </p>
      )}
    </div>
  );
}
