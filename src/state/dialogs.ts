import { createContext, useContext } from "react";

export type SettingsFocus = "folder" | "ffmpeg" | "ytDlp" | "updates";

export type DialogRequest =
  | { type: "addLink"; url: string; onAdded?: () => void }
  | { type: "settings"; focus?: SettingsFocus }
  | { type: "options"; id: string }
  | { type: "remove"; ids: string[] };

export interface Dialogs {
  open: (request: DialogRequest) => void;
}

/**
 * Set by the dialog host. When `closing` is true, the open Dialog plays its exit animation and then
 * calls `onExited`, so the host can unmount it.
 */
export interface DialogExit {
  closing: boolean;
  onExited: () => void;
}

export const DialogExitContext = createContext<DialogExit | null>(null);

export const DialogsContext = createContext<Dialogs | null>(null);

export function useDialogs(): Dialogs {
  const value = useContext(DialogsContext);
  if (!value) throw new Error("useDialogs needs a DialogsContext provider above it.");
  return value;
}
