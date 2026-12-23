import { cx } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import { api } from "../lib/ipc";
import { keys, usePeople } from "../lib/queries";

const SIZES = { sm: "size-6 text-xs", md: "size-10 text-base", lg: "size-24 text-4xl" } as const;

type AvatarProps = {
  person: { id: number; display_name: string; avatar_changed_at: number | null };
  size?: keyof typeof SIZES;
  className?: string;
};

/** Someone's picture, or their initial without one. Their name stands beside it, so it says nothing itself. */
export function Avatar({ person, size = "md", className }: AvatarProps) {
  const changedAt = person.avatar_changed_at;
  const picture = useQuery({
    queryKey: keys.avatar(person.id, changedAt ?? 0),
    queryFn: () => api.getAvatar(person.id),
    enabled: changedAt !== null,
    staleTime: Number.POSITIVE_INFINITY,
  });
  const source = changedAt === null ? null : picture.data;
  return (
    <span
      aria-hidden
      className={cx(
        "flex shrink-0 items-center justify-center overflow-hidden rounded-md border border-border bg-surface-raised font-semibold text-fg-muted uppercase",
        SIZES[size],
        className,
      )}
    >
      {source ? (
        <img src={source} alt="" draggable={false} className="fade-in size-full object-cover" />
      ) : (
        [...person.display_name][0]
      )}
    </span>
  );
}

/** The picture of someone known by id and name alone, as conversations have them. */
export function PersonAvatar({ personId, name }: { personId: number; name: string }) {
  const { data } = usePeople();
  const known = data && [...data.friends, ...data.incoming, ...data.outgoing, ...data.community];
  const person = known?.find(({ id }) => id === personId);
  return (
    <Avatar person={person ?? { id: personId, display_name: name, avatar_changed_at: null }} />
  );
}
