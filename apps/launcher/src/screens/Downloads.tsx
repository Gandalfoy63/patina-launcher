import { EmptyState } from "@patina/ui";
import { Download } from "lucide-react";
import { useT } from "../i18n/I18nProvider";

/** Downloads come from a linked Depot (milestone 4); until then the queue is empty. */
export function Downloads() {
  const t = useT();
  return (
    <div className="p-8">
      <h1 className="mb-6 font-semibold text-fg text-xl">{t("downloads-title")}</h1>
      <EmptyState
        className="mt-16"
        icon={Download}
        title={t("downloads-empty-title")}
        description={t("downloads-empty-description")}
      />
    </div>
  );
}
