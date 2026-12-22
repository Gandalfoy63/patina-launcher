import { Button, Dialog } from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { CircleAlert, Link2, LockKeyhole, TriangleAlert } from "lucide-react";
import { useEffect, useState } from "react";
import { useNavigate } from "react-router";
import { describeError } from "../components/ErrorMessage";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { DEPOT_LINK_EVENT, keys, useDepotStatus } from "../lib/queries";

type Preview = { link: string; address: string; isPinned: boolean };

/** What the user is asked to confirm; the backend validates the link again. */
function preview(link: string): Preview | null {
  try {
    const params = new URL(link).searchParams;
    const address = params.get("url");
    if (!address) return null;
    return { link, address, isPinned: params.has("fingerprint") };
  } catch {
    return null;
  }
}

/**
 * A patina://depot/link opened from a browser or a message. A web page can
 * open that link, so Patina always asks before linking.
 */
export function DepotLinkPrompt() {
  const { t } = useI18n();
  const client = useQueryClient();
  const navigate = useNavigate();
  const [pending, setPending] = useState<Preview | null>(null);
  const current = useDepotStatus();
  const link = useMutation({
    mutationFn: (value: string) => api.linkDepot(value),
    onSuccess: () => {
      setPending(null);
      void client.invalidateQueries({ queryKey: keys.depot });
      void client.invalidateQueries({ queryKey: keys.games });
      void navigate("/settings?tab=depot");
    },
  });

  useEffect(() => {
    // A link that started Patina arrived before this listener.
    void api.takePendingDepotLink().then((value) => value && setPending(preview(value)));
    void api.reportUtcOffset();
    const unlisten = listen<string>(DEPOT_LINK_EVENT, (event) => {
      void api.takePendingDepotLink();
      link.reset();
      setPending(preview(event.payload));
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [link.reset]);

  return (
    <Dialog
      isOpen={pending !== null}
      title={t("depot-confirm-title")}
      closeLabel={t("action-close")}
      onClose={() => setPending(null)}
      footer={
        <>
          <Button variant="ghost" data-autofocus onClick={() => setPending(null)}>
            {t("action-cancel")}
          </Button>
          <Button
            icon={Link2}
            isLoading={link.isPending}
            onClick={() => pending && link.mutate(pending.link)}
          >
            {t("action-link-depot")}
          </Button>
        </>
      }
    >
      {pending && (
        <div className="flex flex-col gap-3">
          <p className="text-fg-muted">{t("depot-confirm-description")}</p>
          <p className="break-all rounded-md bg-surface-raised px-3 py-2 font-semibold text-fg">
            {pending.address}
          </p>
          {current.data?.is_linked && (
            <p className="flex items-center gap-2 text-warning">
              <TriangleAlert aria-hidden size={16} />
              {t("depot-confirm-replaces", { depot: current.data.depot_name ?? "" })}
            </p>
          )}
          {pending.isPinned ? (
            <p className="flex items-center gap-2 text-fg-muted">
              <LockKeyhole aria-hidden size={16} />
              {t("depot-confirm-pinned")}
            </p>
          ) : (
            <p className="flex items-center gap-2 text-fg-muted">
              <TriangleAlert aria-hidden size={16} />
              {t("depot-confirm-public-certificate")}
            </p>
          )}
          {link.isError && (
            <p role="alert" className="reveal-in flex items-center gap-2 text-danger">
              <CircleAlert aria-hidden size={16} />
              {describeError(t, link.error)}
            </p>
          )}
        </div>
      )}
    </Dialog>
  );
}
