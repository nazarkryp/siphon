import { api, type CompatibleCopy, type Download } from "../../api";
import { useNotify, useRunAction } from "../../state/store";

/** The MP4 copy of a finished download, or null. */
export function copyOf(download: Download): CompatibleCopy | null {
  return download.status === "done" ? download.compatibleCopy : null;
}

/** The format of the original file for UI texts: "WebM", "MKV". */
export function originalFormat(fileName: string): string {
  const ext = fileName.split(".").pop()?.toLowerCase() ?? "";
  return ext === "webm" ? "WebM" : ext.toUpperCase() || "original";
}

/** "Skip MP4, keep WebM": stops or drops the MP4 copy. The original file stays. */
export function useSkipCopy() {
  const runAction = useRunAction();
  const notify = useNotify();
  return async (download: Download) => {
    const format = originalFormat(download.fileName);
    const result = await runAction(() => api.skipCompatibleCopy(download.id));
    if (result.ok) notify("info", `The original ${format} file is kept.`);
  };
}
