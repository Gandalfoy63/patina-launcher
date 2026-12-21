import type { DiscordLoginStatus } from "@patina/bindings/DiscordLoginStatus";
import { Button, Dialog } from "@patina/ui";
import { useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { useNavigate } from "react-router";
import { useI18n } from "../i18n/I18nProvider";
import { DISCORD_LOGIN_EVENT, keys } from "../lib/queries";

/** How a Discord sign-in went, once the browser sends the person back. */
export function DiscordLoginResult() {
  const { t } = useI18n();
  const client = useQueryClient();
  const navigate = useNavigate();
  const [status, setStatus] = useState<DiscordLoginStatus | null>(null);

  useEffect(() => {
    const unlisten = listen<DiscordLoginStatus>(DISCORD_LOGIN_EVENT, (event) => {
      setStatus(event.payload);
      if (event.payload === "signed_in") {
        void client.invalidateQueries({ queryKey: keys.depot });
        void client.invalidateQueries({ queryKey: keys.games });
        void navigate("/settings?tab=depot");
      }
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [client, navigate]);

  if (status === null) return null;
  return (
    <Dialog
      isOpen
      title={t(`discord-login-${status}-title`)}
      closeLabel={t("action-close")}
      onClose={() => setStatus(null)}
      footer={
        <Button data-autofocus onClick={() => setStatus(null)}>
          {t("action-close")}
        </Button>
      }
    >
      <p className="text-fg-muted">{t(`discord-login-${status}`)}</p>
    </Dialog>
  );
}
