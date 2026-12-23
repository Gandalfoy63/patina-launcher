import type { StoreTag } from "@patina/bindings/StoreTag";
import { Dialog, EmptyState, Input, Skeleton } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import { SearchX } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";
import { useT } from "../../i18n/I18nProvider";
import { QueryError } from "../ErrorMessage";
import { browseHref } from "./categories";
import { browseMenuQuery } from "./useBrowseMenu";

/** Tags shown before anything is typed; typing looks through all of them. */
const POPULAR_TAGS = 40;
const SKELETON_TAGS = 24;
const GRID = "grid grid-cols-2 gap-1 sm:grid-cols-3 lg:grid-cols-4";

function TagLinks({
  title,
  tags,
  onPick,
}: {
  title: string;
  tags: StoreTag[];
  onPick: () => void;
}) {
  if (tags.length === 0) return null;
  return (
    <section className="flex flex-col gap-2">
      <h3 className="font-semibold text-fg-muted">{title}</h3>
      <ul className={GRID}>
        {tags.map((tag) => (
          <li key={tag.id}>
            <Link
              to={browseHref({ tags: [tag.id] })}
              onClick={onPick}
              className="flex h-10 items-center rounded-md px-3 text-fg outline-none transition-colors duration-(--duration-fast) ease-standard hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-inset"
            >
              <span className="truncate">{tag.name}</span>
            </Link>
          </li>
        ))}
      </ul>
    </section>
  );
}

function GenreList({ onPick }: { onPick: () => void }) {
  const t = useT();
  const menu = useQuery(browseMenuQuery);
  const [text, setText] = useState("");
  const wanted = text.trim().toLowerCase();

  if (menu.isPending) {
    return (
      <div className={GRID} aria-busy="true">
        {Array.from({ length: SKELETON_TAGS }, (_, index) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed-size skeleton list
          <Skeleton key={index} className="h-10" />
        ))}
      </div>
    );
  }
  if (menu.isLoadingError) {
    return <QueryError error={menu.error} onRetry={() => void menu.refetch()} />;
  }
  const matching = (tags: StoreTag[]) =>
    wanted ? tags.filter((tag) => tag.name.toLowerCase().includes(wanted)) : tags;
  const genres = matching(menu.data.genres);
  const tags = wanted ? matching(menu.data.tags) : menu.data.tags.slice(0, POPULAR_TAGS);

  return (
    <div className="flex flex-col gap-4">
      <Input
        data-autofocus
        type="search"
        value={text}
        aria-label={t("store-genres-search")}
        placeholder={t("store-genres-search")}
        onChange={(event) => setText(event.target.value)}
      />
      {/* A set height: the dialog keeps its size while the list gets shorter. */}
      <div className="flex h-[55vh] flex-col gap-6 overflow-y-auto pr-1">
        {genres.length + tags.length === 0 ? (
          <EmptyState icon={SearchX} title={t("store-genres-none", { text: text.trim() })} />
        ) : (
          <>
            <TagLinks title={t("store-genres-heading")} tags={genres} onPick={onPick} />
            <TagLinks
              title={wanted ? t("store-tags-matching") : t("store-tags-heading")}
              tags={tags}
              onPick={onPick}
            />
          </>
        )}
      </div>
    </div>
  );
}

/** Every genre and tag of the store, each leading to its page. */
export function GenreDialog({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const t = useT();
  return (
    <Dialog
      isOpen={isOpen}
      size="lg"
      title={t("store-genres-title")}
      closeLabel={t("action-close")}
      onClose={onClose}
    >
      <GenreList onPick={onClose} />
    </Dialog>
  );
}
