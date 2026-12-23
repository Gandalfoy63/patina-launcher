import type { GameSummary } from "@patina/bindings/GameSummary";
import { Button, Checkbox, Dialog, Field, Input, Skeleton } from "@patina/ui";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Radio, Send } from "lucide-react";
import { useState } from "react";
import { describeError, QueryError } from "../components/ErrorMessage";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";

const MAX_INVITEES = 8;
const LOWEST_PORT = 1024;
const HIGHEST_PORT = 65535;

/** Host netplay or invite friends to this game. */
export function PlayTogether({
  game,
  isInitiallyOpen = false,
}: {
  game: GameSummary;
  isInitiallyOpen?: boolean;
}) {
  const { t } = useI18n();
  const [isOpen, setIsOpen] = useState(isInitiallyOpen);
  const info = useQuery({
    queryKey: ["netplay", game.id],
    queryFn: () => api.getNetplayInfo(game.id),
  });
  if (info.isPending) return <Skeleton className="h-12" />;
  if (info.isLoadingError)
    return <QueryError error={info.error} onRetry={() => void info.refetch()} />;
  const hasNetplay = info.data.has_netplay;
  return (
    <div className="flex flex-col gap-3">
      <p className="text-fg-muted">
        {hasNetplay ? t("together-netplay-hint") : t("together-invite-hint")}
      </p>
      <Button
        icon={hasNetplay ? Radio : Send}
        className="self-start"
        onClick={() => setIsOpen(true)}
      >
        {hasNetplay ? t("together-host") : t("together-invite")}
      </Button>
      {isOpen && (
        <TogetherDialog
          game={game}
          hasNetplay={hasNetplay}
          suggestedAddress={info.data.suggested_address ?? ""}
          defaultPort={info.data.port}
          onClose={() => setIsOpen(false)}
        />
      )}
    </div>
  );
}

function TogetherDialog({
  game,
  hasNetplay,
  suggestedAddress,
  defaultPort,
  onClose,
}: {
  game: GameSummary;
  hasNetplay: boolean;
  suggestedAddress: string;
  defaultPort: number;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const people = useQuery({ queryKey: keys.people, queryFn: api.getPeople });
  const [chosen, setChosen] = useState<number[]>([]);
  const [address, setAddress] = useState(suggestedAddress);
  const [port, setPort] = useState(String(defaultPort));
  const portNumber = Number(port);
  const isPortValid =
    Number.isInteger(portNumber) && portNumber >= LOWEST_PORT && portNumber <= HIGHEST_PORT;
  const start = useMutation({
    mutationFn: () =>
      hasNetplay
        ? api.hostNetplay(game.id, { address: address.trim(), port: portNumber }, chosen)
        : api.inviteFriends(game.id, chosen),
    onSuccess: onClose,
  });
  const canStart = hasNetplay ? address.trim() !== "" && isPortValid : chosen.length > 0;
  const toggle = (id: number, isChosen: boolean) =>
    setChosen((current) =>
      isChosen ? [...current, id].slice(0, MAX_INVITEES) : current.filter((item) => item !== id),
    );
  return (
    <Dialog
      isOpen
      title={
        hasNetplay
          ? t("together-host-title", { title: game.title })
          : t("together-invite-title", { title: game.title })
      }
      closeLabel={t("action-close")}
      onClose={onClose}
      footer={
        <Button
          variant={hasNetplay ? "primary" : "secondary"}
          icon={hasNetplay ? Radio : Send}
          isLoading={start.isPending}
          disabled={!canStart}
          onClick={() => start.mutate()}
        >
          {hasNetplay ? t("together-host-start") : t("together-invite-send")}
        </Button>
      }
    >
      <div className="flex flex-col gap-6">
        {hasNetplay && (
          <div className="flex flex-col gap-4">
            <Field label={t("together-address")} description={t("together-address-hint")}>
              {(id) => (
                <Input
                  id={id}
                  value={address}
                  inputMode="decimal"
                  placeholder="192.168.1.20"
                  onChange={(event) => setAddress(event.target.value)}
                />
              )}
            </Field>
            <Field label={t("together-port")}>
              {(id) => (
                <Input
                  id={id}
                  value={port}
                  inputMode="numeric"
                  className="w-32"
                  onChange={(event) => setPort(event.target.value)}
                />
              )}
            </Field>
          </div>
        )}
        <fieldset className="flex flex-col gap-2">
          <legend className="mb-2 font-semibold">{t("together-friends")}</legend>
          {people.isPending && <Skeleton className="h-20" />}
          {people.isLoadingError && (
            <QueryError error={people.error} onRetry={() => void people.refetch()} />
          )}
          {people.data && people.data.friends.length === 0 && (
            <p className="text-fg-muted">{t("together-no-friends")}</p>
          )}
          {people.data && people.data.friends.length > 0 && (
            <div className="fade-in flex flex-col gap-2">
              {people.data.friends.map((friend) => (
                <Checkbox
                  key={friend.id}
                  label={friend.display_name}
                  checked={chosen.includes(friend.id)}
                  disabled={!chosen.includes(friend.id) && chosen.length >= MAX_INVITEES}
                  onChange={(isChosen) => toggle(friend.id, isChosen)}
                />
              ))}
            </div>
          )}
        </fieldset>
        {start.isError && (
          <p role="alert" className="text-danger">
            {describeError(t, start.error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}
