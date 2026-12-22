import type { BigPictureState } from "@patina/bindings/BigPictureState";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import { api } from "./ipc";

/** Matches `BIG_PICTURE_EVENT` in the backend. */
const BIG_PICTURE_EVENT = "big-picture";
const bigPictureKey = ["big-picture"] as const;
export const systemInfoKey = ["system-info"] as const;

/**
 * Whether Big Picture is on. The backend owns it: the Home button, a new
 * main display or waking from sleep can switch it too.
 */
export function useBigPicture() {
  return useQuery({ queryKey: bigPictureKey, queryFn: api.getBigPicture, staleTime: Infinity });
}

export function useBigPictureEvents() {
  const client = useQueryClient();
  useEffect(() => {
    const unlisten = listen<BigPictureState>(BIG_PICTURE_EVENT, (event) => {
      client.setQueryData(bigPictureKey, event.payload);
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [client]);
}

/** F11 enters or leaves Big Picture from the keyboard. In the Linux session it stays on. */
export function useBigPictureShortcut() {
  const bigPicture = useBigPicture();
  const setBigPicture = useSetBigPicture();
  const isOn = bigPicture.data?.is_on ?? false;
  const isSession = bigPicture.data?.is_session ?? false;
  const { mutate } = setBigPicture;
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "F11" || event.repeat || isSession) return;
      event.preventDefault();
      mutate(!isOn);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isOn, isSession, mutate]);
}

export function useSetBigPicture() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (isOn: boolean) => api.setBigPicture(isOn),
    onSuccess: (state) => client.setQueryData(bigPictureKey, state),
  });
}

export const useSystemInfo = () =>
  useQuery({ queryKey: systemInfoKey, queryFn: api.getSystemInfo });

/** Seats a local profile on a controller at game night, or makes it a guest. */
export function useSetGameNightSeat() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ controller, profileId }: { controller: number; profileId: string | null }) =>
      api.setGameNightSeat(controller, profileId),
    onSuccess: (state) => client.setQueryData(bigPictureKey, state),
  });
}

/** Game night: guests play in Big Picture, and no playtime is recorded. */
export function useSetGameNight() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (isOn: boolean) => api.setGameNight(isOn),
    onSuccess: (state) => client.setQueryData(bigPictureKey, state),
  });
}
