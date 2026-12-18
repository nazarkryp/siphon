import { useEffect, useId, useRef, useState } from "react";
import { api, type Settings, type Theme } from "../../api";
import { Button } from "../../components/Button";
import { Dialog } from "../../components/Dialog";
import { NumberStepper } from "../../components/NumberStepper";
import { SegmentedControl, type Segment } from "../../components/SegmentedControl";
import { Switch } from "../../components/Switch";
import { TextField } from "../../components/TextField";
import { AlertCircleIcon } from "../../components/icons";
import { errorMessage } from "../../lib/errors";
import { defaultPlayer } from "../../lib/platform";
import { applyTheme } from "../../lib/theme";
import type { SettingsFocus } from "../../state/dialogs";
import { useAppData, useStore } from "../../state/store";
import { AppUpdateStatus } from "../app-update/AppUpdateStatus";
import { useToolUpdates } from "../tools/useToolUpdates";
import { addSite, PrefetchSites } from "./PrefetchSites";
import { ToolSetting } from "./ToolSetting";
import "./settings.css";

const THEMES: Segment<Theme>[] = [
  { id: "system", label: "System" },
  { id: "light", label: "Light" },
  { id: "dark", label: "Dark" },
];

interface SettingsDialogProps {
  focus?: SettingsFocus;
  onClose: () => void;
}

export function SettingsDialog({ focus, onClose }: SettingsDialogProps) {
  const { dispatch } = useStore();
  const { settings, tools } = useAppData();
  const { toolUpdates, check } = useToolUpdates();
  const updates = toolUpdates.status === "done" ? toolUpdates.updates : null;
  const ids = {
    downloads: useId(),
    connections: useId(),
    clipboard: useId(),
    clipboardHint: useId(),
    prefetch: useId(),
    prefetchHint: useId(),
    englishTitles: useId(),
    englishTitlesHint: useId(),
    compatible: useId(),
    compatibleHint: useId(),
    theme: useId(),
    themeHint: useId(),
    appUpdates: useId(),
    appUpdatesHint: useId(),
  };
  const folderRef = useRef<HTMLInputElement>(null);
  const ffmpegRef = useRef<HTMLInputElement>(null);
  const ytDlpRef = useRef<HTMLInputElement>(null);
  const updatesRef = useRef<HTMLButtonElement>(null);
  const focusRefs = { folder: folderRef, ffmpeg: ffmpegRef, ytDlp: ytDlpRef, updates: updatesRef };

  const [draft, setDraft] = useState<Settings>(settings);
  const [saving, setSaving] = useState(false);
  const [detecting, setDetecting] = useState(false);
  const [browsing, setBrowsing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [siteInput, setSiteInput] = useState("");
  const [siteError, setSiteError] = useState<string | null>(null);

  function update(patch: Partial<Settings>) {
    setDraft((current) => ({ ...current, ...patch }));
  }

  // Show a theme choice at once. Save keeps it. Cancel goes back to the saved theme.
  const savedTheme = useRef(settings.theme);
  savedTheme.current = settings.theme;
  useEffect(() => {
    applyTheme(draft.theme);
  }, [draft.theme]);
  useEffect(() => () => applyTheme(savedTheme.current), []);

  // Check once per app run. The Tools button ("Check for updates" or "Detect again") checks again.
  useEffect(() => {
    if (toolUpdates.status === "idle") void check();
  }, [toolUpdates.status, check]);

  // An install saves the new tool path in Settings. Show it in the field.
  useEffect(() => {
    update({ ffmpegPath: settings.ffmpegPath });
  }, [settings.ffmpegPath]);
  useEffect(() => {
    update({ ytDlpPath: settings.ytDlpPath });
  }, [settings.ytDlpPath]);

  /** Adds the site in the field to the list. Gives null when the field holds no valid site. */
  function addPendingSite(): string[] | null {
    if (siteInput.trim() === "") return draft.prefetchSites;
    const result = addSite(siteInput, draft.prefetchSites);
    if ("error" in result) {
      setSiteError(result.error);
      return null;
    }
    update({ prefetchSites: result.sites });
    setSiteInput("");
    setSiteError(null);
    return result.sites;
  }

  async function browse() {
    setBrowsing(true);
    setError(null);
    try {
      const picked = await api.pickFolder(draft.downloadFolder || null);
      if (picked) update({ downloadFolder: picked });
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBrowsing(false);
    }
  }

  async function detect() {
    setDetecting(true);
    setError(null);
    void check();
    try {
      dispatch({ type: "toolsChanged", tools: await api.detectTools() });
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setDetecting(false);
    }
  }

  async function save() {
    // A site typed in the field but not added yet is saved too.
    const prefetchSites = addPendingSite();
    if (!prefetchSites) return;
    setSaving(true);
    setError(null);
    try {
      const saved = await api.saveSettings({
        ...draft,
        downloadFolder: draft.downloadFolder.trim(),
        ffmpegPath: draft.ffmpegPath?.trim() || null,
        ytDlpPath: draft.ytDlpPath?.trim() || null,
        prefetchSites,
      });
      dispatch({ type: "settingsSaved", settings: saved });
      onClose();
    } catch (err) {
      setError(errorMessage(err));
      setSaving(false);
    }
  }

  const toolPathsChanged =
    (draft.ffmpegPath ?? "") !== (settings.ffmpegPath ?? "") ||
    (draft.ytDlpPath ?? "") !== (settings.ytDlpPath ?? "");

  return (
    <Dialog
      title="Settings"
      size="md"
      onClose={onClose}
      lightDismiss
      initialFocusRef={focus ? focusRefs[focus] : undefined}
      footer={
        <>
          {error && (
            <div className="dialog__footer-error selectable" role="alert">
              <AlertCircleIcon size="sm" />
              {error}
            </div>
          )}
          <Button onClick={onClose}>Cancel</Button>
          <Button
            variant="primary"
            loading={saving}
            disabled={draft.downloadFolder.trim() === ""}
            onClick={() => void save()}
          >
            Save
          </Button>
        </>
      }
    >
      <div className="settings">
        <section className="settings__section">
          <h3 className="settings__heading">Downloads</h3>
          <div className="settings__item settings__item--stacked">
            <TextField
              ref={folderRef}
              label={<span className="settings__label">Download folder</span>}
              value={draft.downloadFolder}
              onChange={(event) => update({ downloadFolder: event.target.value })}
              trailing={
                <Button loading={browsing} onClick={() => void browse()}>
                  Browse
                </Button>
              }
            />
          </div>
          <div className="settings__item">
            <div className="settings__text">
              <div className="settings__label" id={ids.downloads}>
                Downloads at the same time
              </div>
              <div className="field-hint">1–10. Others wait in the queue.</div>
            </div>
            <NumberStepper
              value={draft.maxDownloads}
              min={1}
              max={10}
              onChange={(maxDownloads) => update({ maxDownloads })}
              labelledBy={ids.downloads}
              decreaseLabel="Fewer downloads"
              increaseLabel="More downloads"
            />
          </div>
          <div className="settings__item">
            <div className="settings__text">
              <div className="settings__label" id={ids.connections}>
                Connections per file
              </div>
              <div className="field-hint">1–16. Also used for HLS segments. Some servers limit this.</div>
            </div>
            <NumberStepper
              value={draft.connectionsPerFile}
              min={1}
              max={16}
              onChange={(connectionsPerFile) => update({ connectionsPerFile })}
              labelledBy={ids.connections}
              decreaseLabel="Fewer connections"
              increaseLabel="More connections"
            />
          </div>
          <div className="settings__item">
            <div className="settings__text">
              <div className="settings__label" id={ids.englishTitles}>
                English titles
              </div>
              <div className="field-hint" id={ids.englishTitlesHint}>
                For YouTube videos, Siphon uses the English title in the file name when the uploader added
                one. Otherwise it keeps the original title.
              </div>
            </div>
            <span className="settings__switch-state" aria-hidden="true">
              {draft.englishTitles ? "On" : "Off"}
            </span>
            <Switch
              checked={draft.englishTitles}
              onChange={(englishTitles) => update({ englishTitles })}
              labelledBy={ids.englishTitles}
              describedBy={ids.englishTitlesHint}
            />
          </div>
          <div className="settings__item">
            <div className="settings__text">
              <div className="settings__label" id={ids.compatible}>
                Save videos in a compatible format
              </div>
              <div className="field-hint" id={ids.compatibleHint}>
                Some videos use a format that {defaultPlayer} cannot open. Siphon changes these videos to
                H.264 after the download. This takes extra time and makes the file bigger.
              </div>
            </div>
            <span className="settings__switch-state" aria-hidden="true">
              {draft.compatibleFormat ? "On" : "Off"}
            </span>
            <Switch
              checked={draft.compatibleFormat}
              onChange={(compatibleFormat) => update({ compatibleFormat })}
              labelledBy={ids.compatible}
              describedBy={ids.compatibleHint}
            />
          </div>
        </section>

        <section className="settings__section">
          <div className="settings__heading-row">
            <h3 className="settings__heading">Tools</h3>
            <Button loading={detecting} onClick={() => void detect()}>
              {tools?.ffmpeg.found && tools.ytDlp.found ? "Check for updates" : "Detect again"}
            </Button>
          </div>
          <ToolSetting
            tool="ffmpeg"
            status={tools?.ffmpeg ?? null}
            detecting={detecting}
            update={updates?.ffmpeg ?? null}
            required
            value={draft.ffmpegPath ?? ""}
            onChange={(ffmpegPath) => update({ ffmpegPath })}
            inputRef={ffmpegRef}
            hint="Joins HLS segments and merges video with audio. Streams are copied, never re-encoded."
          />
          <ToolSetting
            tool="ytDlp"
            status={tools?.ytDlp ?? null}
            detecting={detecting}
            update={updates?.ytDlp ?? null}
            required={false}
            value={draft.ytDlpPath ?? ""}
            onChange={(ytDlpPath) => update({ ytDlpPath })}
            inputRef={ytDlpRef}
            hint="Only used for sites Siphon can’t read by itself, for example YouTube."
          />
          {toolPathsChanged && (
            <p className="field-hint settings__note">
              Save first. Then the status shows the tools at the new paths.
            </p>
          )}
          <p className="field-hint settings__note">
            Siphon downloads the official builds (yt-dlp from GitHub, ffmpeg from gyan.dev) and
            checks their SHA-256 checksums.
          </p>
        </section>

        <section className="settings__section">
          <h3 className="settings__heading">Clipboard</h3>
          <div className="settings__item">
            <div className="settings__text">
              <div className="settings__label" id={ids.clipboard}>
                Watch the clipboard
              </div>
              <div className="field-hint" id={ids.clipboardHint}>
                When you copy a link Siphon can download, it asks before adding it.
              </div>
            </div>
            <span className="settings__switch-state" aria-hidden="true">
              {draft.clipboardWatch ? "On" : "Off"}
            </span>
            <Switch
              checked={draft.clipboardWatch}
              onChange={(clipboardWatch) => update({ clipboardWatch })}
              labelledBy={ids.clipboard}
              describedBy={ids.clipboardHint}
            />
          </div>
          <div className="settings__item">
            <div className="settings__text">
              <div className="settings__label" id={ids.prefetch}>
                Smart prefetch
              </div>
              <div className="field-hint" id={ids.prefetchHint}>
                When you copy a link from YouTube, Vimeo or another video site, Siphon finds its formats right
                away, so Add opens without a wait. Siphon skips other links, because some links work only once.
              </div>
            </div>
            <span className="settings__switch-state" aria-hidden="true">
              {draft.clipboardWatch && draft.smartPrefetch ? "On" : "Off"}
            </span>
            <Switch
              checked={draft.clipboardWatch && draft.smartPrefetch}
              onChange={(smartPrefetch) => update({ smartPrefetch })}
              labelledBy={ids.prefetch}
              describedBy={ids.prefetchHint}
              disabled={!draft.clipboardWatch}
            />
          </div>
          <PrefetchSites
            sites={draft.prefetchSites}
            input={siteInput}
            error={siteError}
            disabled={!draft.clipboardWatch || !draft.smartPrefetch}
            onInputChange={(input) => {
              setSiteInput(input);
              setSiteError(null);
            }}
            onAdd={() => void addPendingSite()}
            onRemove={(site) => update({ prefetchSites: draft.prefetchSites.filter((s) => s !== site) })}
          />
        </section>

        <section className="settings__section">
          <h3 className="settings__heading">Updates</h3>
          <AppUpdateStatus buttonRef={updatesRef} />
          <div className="settings__item">
            <div className="settings__text">
              <div className="settings__label" id={ids.appUpdates}>
                Check for updates at start
              </div>
              <div className="field-hint" id={ids.appUpdatesHint}>
                Siphon asks the update server once when it starts. It installs an update only when you
                click Install.
              </div>
            </div>
            <span className="settings__switch-state" aria-hidden="true">
              {draft.checkAppUpdates ? "On" : "Off"}
            </span>
            <Switch
              checked={draft.checkAppUpdates}
              onChange={(checkAppUpdates) => update({ checkAppUpdates })}
              labelledBy={ids.appUpdates}
              describedBy={ids.appUpdatesHint}
            />
          </div>
        </section>

        <section className="settings__section">
          <h3 className="settings__heading">Appearance</h3>
          <div className="settings__item settings__item--last">
            <div className="settings__text">
              <div className="settings__label" id={ids.theme}>
                Theme
              </div>
              <div className="field-hint" id={ids.themeHint}>
                System follows the theme of your computer.
              </div>
            </div>
            <SegmentedControl
              items={THEMES}
              selected={draft.theme}
              onSelect={(theme) => update({ theme })}
              labelledBy={ids.theme}
              describedBy={ids.themeHint}
            />
          </div>
        </section>
      </div>
    </Dialog>
  );
}
