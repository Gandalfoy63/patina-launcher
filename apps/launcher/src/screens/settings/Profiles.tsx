import type { Bootstrap } from "@patina/bindings/Bootstrap";
import type { Profile } from "@patina/bindings/Profile";
import { Badge, Button, Dialog, Field, Input, Select, Switch } from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
  Baby,
  KeyRound,
  Lock,
  Pencil,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  UserPlus,
  UserRound,
} from "lucide-react";
import { useState } from "react";
import { useProfileSwitch } from "../../components/ProfileSwitch";
import { useI18n } from "../../i18n/I18nProvider";
import { api } from "../../lib/ipc";
import { useUpdateSettings } from "../../lib/queries";
import { ErrorLine, MotionList, Reveal, Swap } from "./motion";

/** PEGI ages; they match `profiles::AGE_LIMITS` in the backend. */
const AGE_LIMITS = [3, 7, 12, 16, 18] as const;
const MIN_PIN_LENGTH = 4;
const MAX_PIN_LENGTH = 8;

export function Profiles({ bootstrap }: { bootstrap: Bootstrap }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const updateSettings = useUpdateSettings();
  const [isCreating, setIsCreating] = useState(false);
  const [name, setName] = useState("");
  const [editing, setEditing] = useState<Profile | null>(null);
  const [pendingDelete, setPendingDelete] = useState<Profile | null>(null);
  const active = bootstrap.profiles.find((profile) => profile.id === bootstrap.active_profile_id);
  const isLocked = active?.is_child ?? false;
  const profileSwitch = useProfileSwitch(active);
  const refresh = () => client.invalidateQueries();
  const create = useMutation({
    mutationFn: api.createProfile,
    onSuccess: () => {
      setIsCreating(false);
      setName("");
      void refresh();
    },
  });
  const remove = useMutation({
    mutationFn: api.deleteProfile,
    onSuccess: () => {
      setPendingDelete(null);
      void refresh();
    },
  });
  const error =
    create.error ?? profileSwitch.mutation.error ?? remove.error ?? updateSettings.error;

  return (
    <div className="flex flex-col gap-6">
      {isLocked && (
        <p className="flex items-center gap-2 rounded-md border border-border bg-surface p-3 text-fg-muted">
          <Lock aria-hidden size={16} />
          {t("profiles-locked")}
        </p>
      )}
      <Switch
        icon={ShieldAlert}
        label={t("setting-hide-adult")}
        description={t("setting-hide-adult-help")}
        checked={bootstrap.settings.hide_adult_content}
        disabled={isLocked}
        onChange={(checked) => {
          if (updateSettings.isPending) return;
          updateSettings.mutate({ ...bootstrap.settings, hide_adult_content: checked });
        }}
      />
      <MotionList className="flex flex-col gap-2">
        {bootstrap.profiles.map((profile) => {
          const isActive = profile.id === bootstrap.active_profile_id;
          return (
            <li
              key={profile.id}
              className="flex flex-wrap items-center gap-3 rounded-md border border-border bg-surface p-3"
            >
              <span className="min-w-0 flex-1 truncate text-fg">{profile.name}</span>
              {profile.is_child && (
                <Badge tone="info" icon={Baby}>
                  {t("profile-child")}
                </Badge>
              )}
              {profile.age_limit !== null && (
                <Badge>{t("profile-age-limit-badge", { age: profile.age_limit })}</Badge>
              )}
              {profile.has_pin && <Badge icon={KeyRound}>{t("profile-has-pin")}</Badge>}
              <Swap id={isActive ? "active" : "other"}>
                {isActive ? (
                  <Badge tone="accent">{t("profile-active")}</Badge>
                ) : (
                  <Button
                    variant="secondary"
                    size="sm"
                    isLoading={
                      profileSwitch.mutation.isPending &&
                      profileSwitch.mutation.variables?.profileId === profile.id
                    }
                    onClick={() => profileSwitch.switchTo(profile)}
                  >
                    {t("action-switch")}
                  </Button>
                )}
              </Swap>
              {!isLocked && (
                <Button variant="ghost" size="sm" icon={Pencil} onClick={() => setEditing(profile)}>
                  {t("action-edit")}
                </Button>
              )}
              {!isLocked && !isActive && (
                <Button
                  variant="ghost"
                  size="sm"
                  icon={Trash2}
                  onClick={() => setPendingDelete(profile)}
                >
                  {t("action-delete")}
                </Button>
              )}
            </li>
          );
        })}
      </MotionList>
      {!isLocked && (
        <Button
          variant="secondary"
          icon={UserPlus}
          className="self-start"
          onClick={() => setIsCreating(true)}
        >
          {t("action-add-profile")}
        </Button>
      )}
      <ErrorLine error={error} />
      {profileSwitch.dialog}

      <Dialog
        isOpen={isCreating}
        title={t("action-add-profile")}
        closeLabel={t("action-cancel")}
        onClose={() => setIsCreating(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setIsCreating(false)}>
              {t("action-cancel")}
            </Button>
            <Button
              isLoading={create.isPending}
              disabled={name.trim().length === 0}
              onClick={() => create.mutate(name)}
            >
              {t("action-create")}
            </Button>
          </>
        }
      >
        <Field icon={UserRound} label={t("profile-name")}>
          {(id) => (
            <Input
              id={id}
              value={name}
              maxLength={40}
              data-autofocus
              onChange={(event) => setName(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter" && name.trim()) create.mutate(name);
              }}
            />
          )}
        </Field>
      </Dialog>

      {editing && (
        <EditProfileDialog
          // A new key per profile resets the form when another one opens.
          key={editing.id}
          profile={editing}
          isActive={editing.id === bootstrap.active_profile_id}
          onClose={() => setEditing(null)}
        />
      )}

      <Dialog
        isOpen={pendingDelete !== null}
        title={t("profile-delete-title")}
        closeLabel={t("action-cancel")}
        onClose={() => setPendingDelete(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setPendingDelete(null)}>
              {t("action-cancel")}
            </Button>
            <Button
              variant="danger"
              icon={Trash2}
              isLoading={remove.isPending}
              onClick={() => pendingDelete && remove.mutate(pendingDelete.id)}
            >
              {t("action-delete")}
            </Button>
          </>
        }
      >
        <p className="text-fg-muted">
          {t("profile-delete-body", { name: pendingDelete?.name ?? "" })}
        </p>
      </Dialog>
    </div>
  );
}

type EditProfileDialogProps = { profile: Profile; isActive: boolean; onClose: () => void };

function EditProfileDialog({ profile, isActive, onClose }: EditProfileDialogProps) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [name, setName] = useState(profile.name);
  const [ageLimit, setAgeLimit] = useState<number | null>(profile.age_limit);
  const [isChild, setIsChild] = useState(profile.is_child);
  const [pin, setPin] = useState("");
  const [isRemovingPin, setIsRemovingPin] = useState(false);
  const isPinValid = pin.length === 0 || pin.length >= MIN_PIN_LENGTH;
  const save = useMutation({
    mutationFn: async () => {
      if (name.trim() !== profile.name) await api.renameProfile(profile.id, name);
      // Child profiles have no PIN, and the backend refuses PIN changes once
      // a profile is a child, so the PIN goes first.
      if (isChild && profile.has_pin) await api.setProfilePin(profile.id, null);
      await api.setProfileLimits(profile.id, { age_limit: ageLimit, is_child: isChild });
      if (!isChild && pin.length > 0) await api.setProfilePin(profile.id, pin);
      if (!isChild && isRemovingPin) await api.setProfilePin(profile.id, null);
    },
    onSuccess: () => {
      void client.invalidateQueries();
      onClose();
    },
  });

  return (
    <Dialog
      isOpen
      title={t("profile-edit-title", { name: profile.name })}
      closeLabel={t("action-cancel")}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("action-cancel")}
          </Button>
          <Button
            isLoading={save.isPending}
            disabled={name.trim().length === 0 || !isPinValid}
            onClick={() => save.mutate()}
          >
            {t("action-save")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-5">
        <Field icon={UserRound} label={t("profile-name")}>
          {(id) => (
            <Input
              id={id}
              value={name}
              maxLength={40}
              data-autofocus
              onChange={(event) => setName(event.target.value)}
            />
          )}
        </Field>
        <Field
          icon={ShieldCheck}
          label={t("profile-age-limit")}
          description={t("profile-age-limit-help")}
        >
          {(id) => (
            <Select
              id={id}
              value={ageLimit === null ? "" : String(ageLimit)}
              onChange={(value) => setAgeLimit(value === "" ? null : Number(value))}
              options={[
                { value: "", label: t("profile-no-age-limit") },
                ...AGE_LIMITS.map((age) => ({
                  value: String(age),
                  label: t("profile-age-limit-badge", { age }),
                })),
              ]}
            />
          )}
        </Field>
        <Switch
          icon={Baby}
          label={t("profile-child")}
          description={isActive ? t("profile-child-active-help") : t("profile-child-help")}
          checked={isChild}
          disabled={isActive}
          onChange={setIsChild}
        />
        <Reveal when={!isChild}>
          <Field
            label={profile.has_pin ? t("profile-change-pin") : t("profile-set-pin")}
            description={t("profile-pin-help")}
          >
            {(id) => (
              <Input
                id={id}
                type="password"
                inputMode="numeric"
                autoComplete="new-password"
                maxLength={MAX_PIN_LENGTH}
                value={pin}
                onChange={(event) => {
                  setPin(event.target.value.replace(/\D/g, ""));
                  setIsRemovingPin(false);
                }}
              />
            )}
          </Field>
        </Reveal>
        <Reveal when={!isChild && profile.has_pin}>
          <Switch
            icon={KeyRound}
            label={t("profile-remove-pin")}
            checked={isRemovingPin}
            onChange={(checked) => {
              setIsRemovingPin(checked);
              if (checked) setPin("");
            }}
          />
        </Reveal>
        <Reveal when={!isPinValid}>
          <p className="text-fg-muted">{t("profile-pin-length")}</p>
        </Reveal>
        <ErrorLine error={save.error} />
      </div>
    </Dialog>
  );
}
