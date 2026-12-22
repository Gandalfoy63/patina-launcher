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
