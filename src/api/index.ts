import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AddLinksResult,
  AddRequest,
  AppState,
  AppUpdate,
  AppUpdateProgress,
  ClipboardPrompt,
  Download,
  ResolveResult,
  Settings,
  ToolId,
  ToolInstallProgress,
  ToolUpdates,
  ToolsStatus,
} from "./types";

export * from "./types";

// Commands. Rust names are in snake_case. Tauri maps the camelCase argument keys.
export const api = {
  getState: () => invoke<AppState>("get_state"),
  resolveLink: (url: string, referer: string | null, userAgent: string | null) =>
    invoke<ResolveResult>("resolve_link", { url, referer, userAgent }),
  cancelPrefetch: () => invoke<void>("cancel_prefetch"),
  /** The link and theme of the clipboard prompt window. */
  getClipboardPrompt: () => invoke<ClipboardPrompt>("get_clipboard_prompt"),
  /** Closes the clipboard prompt window. A running prefetch continues. */
  closeClipboardPrompt: () => invoke<void>("close_clipboard_prompt"),
  /** Closes the clipboard prompt window and opens Add link in the main window. */
  addClipboardLink: (url: string) => invoke<void>("add_clipboard_link", { url }),
  addDownload: (request: AddRequest) => invoke<Download>("add_download", { request }),
  addLinks: (urls: string[]) => invoke<AddLinksResult>("add_links", { urls }),
  pause: (id: string) => invoke<void>("pause_download", { id }),
  resume: (id: string) => invoke<void>("resume_download", { id }),
  startNow: (id: string) => invoke<void>("start_now", { id }),
  retry: (id: string) => invoke<void>("retry_download", { id }),
  cancel: (id: string) => invoke<void>("cancel_download", { id }),
  /** Keeps the original file and stops or drops its MP4 copy. */
  skipCompatibleCopy: (id: string) => invoke<void>("skip_compatible_copy", { id }),
  /** Starts the MP4 copy of a finished download again. */
  makeCompatibleCopy: (id: string) => invoke<void>("make_compatible_copy", { id }),
  remove: (id: string, deleteFile: boolean) => invoke<void>("remove_download", { id, deleteFile }),
  updateOptions: (id: string, referer: string | null, userAgent: string | null) =>
    invoke<void>("update_options", { id, referer, userAgent }),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  detectTools: () => invoke<ToolsStatus>("detect_tools"),
  /** Reads the newest release of each tool from GitHub. */
  checkToolUpdates: () => invoke<ToolUpdates>("check_tool_updates"),
  /** Downloads the latest build, checks its SHA-256, saves its path in Settings. */
  installTool: (tool: ToolId) => invoke<ToolsStatus>("install_tool", { tool }),
  /** Asks the update server for a newer Siphon. Null when this version is the newest. */
  checkAppUpdate: () => invoke<AppUpdate | null>("check_app_update"),
  /**
   * Downloads, verifies and installs the update from the last check, then restarts Siphon.
   * Settles only when a step fails.
   */
  installAppUpdate: () => invoke<void>("install_app_update"),
  pickFolder: (start: string | null) => invoke<string | null>("pick_folder", { start }),
  freeSpace: (folder: string) => invoke<number | null>("free_space", { folder }),
  openFile: (id: string) => invoke<void>("open_file", { id }),
  showInFolder: (id: string) => invoke<void>("show_in_folder", { id }),
};

// Events from Rust.
export const events = {
  onDownloadUpdated: (cb: (d: Download) => void): Promise<UnlistenFn> =>
    listen<Download>("download-updated", (e) => cb(e.payload)),
  onDownloadRemoved: (cb: (id: string) => void): Promise<UnlistenFn> =>
    listen<{ id: string }>("download-removed", (e) => cb(e.payload.id)),
  onToolsChanged: (cb: (t: ToolsStatus) => void): Promise<UnlistenFn> =>
    listen<ToolsStatus>("tools-changed", (e) => cb(e.payload)),
  /** To the clipboard prompt window: a new link was copied while it is open. */
  onClipboardLink: (cb: (url: string) => void): Promise<UnlistenFn> =>
    listen<{ url: string }>("clipboard-link", (e) => cb(e.payload.url)),
  /** To the main window: the user clicked Add in the clipboard prompt window. */
  onClipboardAdd: (cb: (url: string) => void): Promise<UnlistenFn> =>
    listen<{ url: string }>("clipboard-add", (e) => cb(e.payload.url)),
  onToolInstallProgress: (cb: (p: ToolInstallProgress) => void): Promise<UnlistenFn> =>
    listen<ToolInstallProgress>("tool-install-progress", (e) => cb(e.payload)),
  onAppUpdateProgress: (cb: (p: AppUpdateProgress) => void): Promise<UnlistenFn> =>
    listen<AppUpdateProgress>("app-update-progress", (e) => cb(e.payload)),
};
