import { api, type Download } from "../../api";
import { useDialogs } from "../../state/dialogs";
import { useRunAction } from "../../state/store";

/**
 * "Download again" for a row whose file is missing: opens Add link with the saved link, so the
 * streams are resolved again (old yt-dlp links expire). When the new download is added, the old
 * row goes away. It has no file to delete.
 */
export function useDownloadAgain() {
  const dialogs = useDialogs();
  const runAction = useRunAction();
  return (download: Download) =>
    dialogs.open({
      type: "addLink",
      url: download.sourceUrl,
      onAdded: () => void runAction(() => api.remove(download.id, false)),
    });
}
