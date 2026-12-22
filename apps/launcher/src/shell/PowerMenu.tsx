import type { PowerAction } from "@patina/bindings/PowerAction";
import { Button, Dialog } from "@patina/ui";
import { useMutation } from "@tanstack/react-query";
import { LogOut, type LucideIcon, Monitor, Moon, Power, RotateCcw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { describeError } from "../components/ErrorMessage";
import { useI18n } from "../i18n/I18nProvider";
import { useBigPicture, useSetBigPicture } from "../lib/bigPicture";
import { api } from "../lib/ipc";

type Choice = { id: PowerAction | "exit"; icon: LucideIcon };

/** Restart and shut down end every app, so they ask once more. */
const NEEDS_CONFIRMATION = new Set<Choice["id"]>(["restart", "shut_down"]);

/**
 * Big Picture's power menu: leave Big Picture (or, in the Patina session,
 * switch to the desktop), sleep, restart, shut down.
 */
export function PowerMenu({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const { t } = useI18n();
  const bigPicture = useBigPicture();
  const setBigPicture = useSetBigPicture();
  const [pending, setPending] = useState<Choice["id"] | null>(null);
  const power = useMutation({ mutationFn: api.powerAction });
  const isSession = bigPicture.data?.is_session ?? false;

  const choices: Choice[] = [
    isSession ? { id: "switch_to_desktop", icon: Monitor } : { id: "exit", icon: LogOut },
    { id: "sleep", icon: Moon },
    { id: "restart", icon: RotateCcw },
    { id: "shut_down", icon: Power },
  ];

  // Confirming, or taking it back, replaces the focused button: without this a
  // controller would be left with nothing to press.
  const contentRef = useRef<HTMLDivElement>(null);
  const shownPending = useRef(pending);
  useEffect(() => {
    if (shownPending.current === pending) return;
    shownPending.current = pending;
    if (isOpen) contentRef.current?.querySelector<HTMLElement>("[data-autofocus]")?.focus();
  }, [pending, isOpen]);

  const close = () => {
    setPending(null);
    power.reset();
    onClose();
  };
  const run = (id: Choice["id"]) => {
    if (id === "exit") {
      close();
      setBigPicture.mutate(false);
      return;
    }
    if (NEEDS_CONFIRMATION.has(id) && pending !== id) {
      setPending(id);
      return;
    }
    power.mutate(id, { onSuccess: close });
  };

  return (
    <Dialog isOpen={isOpen} title={t("power-title")} closeLabel={t("action-close")} onClose={close}>
      <div className="flex flex-col gap-2">
        {/* As tall as the four choices, so confirming does not resize the dialog. */}
        <div
          ref={contentRef}
          key={pending ?? "choices"}
          className="fade-in flex min-h-46 flex-col gap-2"
        >
          {pending ? (
            <>
              <p className="text-fg-muted">{t(`power-confirm-${pending}`)}</p>
              <div className="flex gap-2">
                <Button data-autofocus isLoading={power.isPending} onClick={() => run(pending)}>
                  {t(`power-${pending}`)}
                </Button>
                <Button variant="secondary" onClick={() => setPending(null)}>
                  {t("action-cancel")}
                </Button>
              </div>
            </>
          ) : (
            choices.map(({ id, icon }, index) => (
              <Button
                key={id}
                variant="secondary"
                icon={icon}
                data-autofocus={index === 0 ? true : undefined}
                isLoading={power.isPending && power.variables === id}
                onClick={() => run(id)}
              >
                {t(`power-${id}`)}
              </Button>
            ))
          )}
        </div>
        {power.isError && (
          <p role="alert" className="reveal-in text-danger">
            {describeError(t, power.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}
