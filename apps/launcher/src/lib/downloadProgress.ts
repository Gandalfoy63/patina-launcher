import type { DownloadProgress } from "@patina/bindings/DownloadProgress";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { DOWNLOAD_PROGRESS_EVENT } from "./queries";

/** A minute of samples at one progress event every half second. */
export const GRAPH_SAMPLES = 120;

export type Live = { progress: DownloadProgress | null; samples: number[] };

/** Progress events for the running download, with a minute of speed samples. */
export function useLiveProgress(): Live {
  const [live, setLive] = useState<Live>({ progress: null, samples: [] });
  useEffect(() => {
    const unlisten = listen<DownloadProgress>(DOWNLOAD_PROGRESS_EVENT, (event) => {
      setLive((previous) => {
        const isSameDownload = previous.progress?.id === event.payload.id;
        const samples = isSameDownload ? previous.samples : [];
        return {
          progress: event.payload,
          samples: [...samples, event.payload.bytes_per_second].slice(-GRAPH_SAMPLES),
        };
      });
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);
  return live;
}
