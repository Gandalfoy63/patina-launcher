import { Badge } from "@patina/ui";
import { CirclePause } from "lucide-react";
import { Link } from "react-router";
import { useT } from "../i18n/I18nProvider";
import { useBootstrap } from "../lib/queries";

/** Always in view while play tracking is paused, so it is never forgotten on. */
export function TrackingPaused() {
  const t = useT();
  const isPaused = useBootstrap().data?.settings.pause_tracking ?? false;
  if (!isPaused) return null;
  return (
    <Link
      to="/settings?tab=privacy"
      className="fade-in rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-focus"
    >
      <Badge tone="warning">
        <span className="flex items-center gap-1">
          <CirclePause aria-hidden size={14} />
          {t("privacy-tracking-paused")}
        </span>
      </Badge>
    </Link>
  );
}
