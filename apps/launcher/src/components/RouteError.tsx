import { Button, ErrorState } from "@patina/ui";
import { RotateCw } from "lucide-react";
import { useRouteError } from "react-router";
import { useT } from "../i18n/I18nProvider";

/** Shown when a screen fails to render, instead of a blank or developer page. */
export function RouteError() {
  const t = useT();
  const error = useRouteError();
  console.error("Screen failed to render:", error);
  return (
    <div className="p-8">
      <ErrorState
        title={t("error-title")}
        message={t("error-screen")}
        action={
          <Button variant="secondary" icon={RotateCw} onClick={() => window.location.reload()}>
            {t("action-reload")}
          </Button>
        }
      />
    </div>
  );
}
