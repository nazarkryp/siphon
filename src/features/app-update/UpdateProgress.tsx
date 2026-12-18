import type { AppUpdateProgress } from "../../api";
import { ProgressBar } from "../../components/ProgressBar";
import { AlertCircleIcon } from "../../components/icons";
import { formatBytes, formatPercent } from "../../lib/format";
import "../tools/tools.css";

function describe(progress: AppUpdateProgress | null): { text: string; value: number | null } {
  if (!progress) return { text: "Starting the download…", value: null };
  const { downloaded, total } = progress;
  if (total && downloaded >= total) return { text: "Installing… Siphon restarts in a moment.", value: null };
  if (total) {
    const value = downloaded / total;
    return {
      text: `Downloading ${formatPercent(value)} · ${formatBytes(downloaded)} of ${formatBytes(total)}`,
      value,
    };
  }
  return { text: `Downloading · ${formatBytes(downloaded)}`, value: null };
}

/** Download progress of a Siphon update. */
export function UpdateProgress({ progress }: { progress: AppUpdateProgress | null }) {
  const { text, value } = describe(progress);
  return (
    <div className="install-progress">
      <div className="install-progress__text num">{text}</div>
      <ProgressBar value={value} tone="downloading" label="Downloading the Siphon update" />
    </div>
  );
}

export function UpdateError({ message }: { message: string }) {
  return (
    <div className="install-error selectable" role="alert">
      <AlertCircleIcon size="sm" />
      <span>{message}</span>
    </div>
  );
}
