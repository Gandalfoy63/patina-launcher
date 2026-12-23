import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { Link } from "react-router";
import { useT } from "../../i18n/I18nProvider";

/** A section's title with the way to all of it, as over the card rows. */
export function SectionHeader({
  id,
  title,
  icon: Icon,
  href,
  children,
}: {
  id: string;
  title: string;
  icon?: LucideIcon;
  href?: string;
  children?: ReactNode;
}) {
  const t = useT();
  return (
    <div className="flex items-baseline justify-between gap-4">
      <h2 id={id} className="flex min-w-0 items-center gap-2 font-semibold text-fg text-lg">
        {Icon && <Icon aria-hidden size="1.25rem" className="shrink-0 text-accent" />}
        <span className="truncate">{title}</span>
      </h2>
      <span className="ml-auto" />
      {children}
      {href && (
        <Link
          to={href}
          data-row-link
          aria-label={t("discover-see-all-of", { title })}
          className="shrink-0 rounded-sm text-fg-muted text-sm outline-none hover:text-fg focus-visible:ring-2 focus-visible:ring-focus"
        >
          {t("action-see-all")}
        </Link>
      )}
    </div>
  );
}
