import type { EditedField } from "@patina/bindings/EditedField";
import type { GameDetail } from "@patina/bindings/GameDetail";
import { Button, Dialog, Field, Input } from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { ImageUp, RotateCcw } from "lucide-react";
import { useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { api, fileUrl } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError } from "./ErrorMessage";

type ArtField = Extract<EditedField, "cover" | "hero" | "logo">;
const ART_FIELDS: ArtField[] = ["cover", "hero", "logo"];
const IMAGE_EXTENSIONS = ["png", "jpg", "jpeg", "webp"];
/** The preview keeps each image's usual shape: cover 2:3, hero wide, logo free. */
const PREVIEW_CLASSES: Record<ArtField, string> = {
  cover: "aspect-[2/3] w-16",
  hero: "aspect-[3/1] w-48",
  logo: "h-16 w-32",
};

function parseTags(text: string): string[] {
  return text
    .split(",")
    .map((tag) => tag.trim())
    .filter((tag) => tag.length > 0);
}

/** Name, tags and art of a game. Edits survive metadata refreshes. */
export function EditGameDialog({
  game,
  isOpen,
  onClose,
}: {
  game: GameDetail;
  isOpen: boolean;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [title, setTitle] = useState(game.summary.title);
  const [tags, setTags] = useState(game.tags.join(", "));
  const gameId = game.summary.id;
  const isEdited = (field: EditedField) => game.edited.includes(field);

  const applied = (detail: GameDetail) => {
    client.setQueryData(keys.game(gameId), detail);
    void client.invalidateQueries({ queryKey: keys.games });
  };
  const save = useMutation({
    mutationFn: () => {
      const hasNewTitle = title.trim() !== game.summary.title;
      const newTags = parseTags(tags);
      const hasNewTags = newTags.join("\n") !== game.tags.join("\n");
      return api.editGame(gameId, hasNewTitle ? title : null, hasNewTags ? newTags : null);
    },
    onSuccess: (detail) => {
      applied(detail);
      onClose();
    },
  });
  const reset = useMutation({
    mutationFn: (field: EditedField) => api.resetGameEdit(gameId, field),
    onSuccess: (detail, field) => {
      applied(detail);
      if (field === "title") setTitle(detail.summary.title);
      if (field === "tags") setTags(detail.tags.join(", "));
    },
  });
  const pickArt = useMutation({
    mutationFn: async (field: ArtField) => {
      const picked = await open({
        multiple: false,
        title: t(`edit-art-${field}`),
        filters: [{ name: t("edit-art-images"), extensions: IMAGE_EXTENSIONS }],
      });
      if (typeof picked !== "string") return null;
      return api.setGameArt(gameId, field, picked);
    },
    onSuccess: (detail) => detail && applied(detail),
  });
  const error = save.error ?? reset.error ?? pickArt.error;
  const artPath: Record<ArtField, string | null> = {
    cover: game.summary.cover_path,
    hero: game.summary.hero_path ?? game.summary.header_path,
    logo: game.logo_path,
  };

  return (
    <Dialog
      isOpen={isOpen}
      size="lg"
      title={t("edit-game-title")}
      closeLabel={t("action-cancel")}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("action-cancel")}
          </Button>
          <Button
            isLoading={save.isPending}
            disabled={title.trim().length === 0}
            onClick={() => save.mutate()}
          >
            {t("action-save")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-6">
        <p className="text-fg-muted">{t("edit-game-help")}</p>
        <div className="flex items-end gap-2">
          <Field label={t("edit-game-name")}>
            {(id) => (
              <Input
                id={id}
                value={title}
                maxLength={200}
                data-autofocus
                onChange={(event) => setTitle(event.target.value)}
              />
            )}
          </Field>
          {isEdited("title") && (
            <Button
              variant="ghost"
              icon={RotateCcw}
              className="fade-in"
              isLoading={reset.isPending && reset.variables === "title"}
              onClick={() => reset.mutate("title")}
            >
              {t("action-reset")}
            </Button>
          )}
        </div>
        <div className="flex items-end gap-2">
          <Field label={t("edit-game-tags")} description={t("edit-game-tags-hint")}>
            {(id) => (
              <Input id={id} value={tags} onChange={(event) => setTags(event.target.value)} />
            )}
          </Field>
          {isEdited("tags") && (
            <Button
              variant="ghost"
              icon={RotateCcw}
              className="fade-in"
              isLoading={reset.isPending && reset.variables === "tags"}
              onClick={() => reset.mutate("tags")}
            >
              {t("action-reset")}
            </Button>
          )}
        </div>
        <ul className="flex flex-col gap-4" aria-label={t("edit-art-heading")}>
          {ART_FIELDS.map((field) => {
            const preview = fileUrl(artPath[field]);
            return (
              <li key={field} className="flex items-center gap-4">
                <div
                  className={`${PREVIEW_CLASSES[field]} shrink-0 overflow-hidden rounded-sm border border-border bg-surface`}
                >
                  {preview && <img src={preview} alt="" className="h-full w-full object-contain" />}
                </div>
                <span className="min-w-0 flex-1 text-fg">{t(`edit-art-${field}`)}</span>
                <Button
                  variant="secondary"
                  icon={ImageUp}
                  isLoading={pickArt.isPending && pickArt.variables === field}
                  onClick={() => pickArt.mutate(field)}
                >
                  {t("action-choose-image")}
                </Button>
                {isEdited(field) && (
                  <Button
                    variant="ghost"
                    icon={RotateCcw}
                    className="fade-in"
                    isLoading={reset.isPending && reset.variables === field}
                    onClick={() => reset.mutate(field)}
                  >
                    {t("action-reset")}
                  </Button>
                )}
              </li>
            );
          })}
        </ul>
        {error && (
          <p role="alert" className="reveal-in text-danger">
            {describeError(t, error)}
          </p>
        )}
      </div>
    </Dialog>
  );
}
