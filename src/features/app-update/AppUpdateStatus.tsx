import type { Ref } from "react";
import { Button } from "../../components/Button";
import { UpdateError, UpdateProgress } from "./UpdateProgress";
import { installableUpdate, useAppUpdate } from "./useAppUpdate";
import "./app-update.css";

/** The "Siphon <version>" row in Settings: check, result, release notes and install. */
export function AppUpdateStatus({ buttonRef }: { buttonRef?: Ref<HTMLButtonElement> }) {
  const { appUpdate, appVersion, check, install } = useAppUpdate();
  const update = appUpdate.status === "installing" ? appUpdate.update : installableUpdate(appUpdate);

  return (
    <div className="settings__item settings__item--stacked">
      <div className="app-update__row">
        <div className="settings__text">
          <div className="settings__label">Siphon {appVersion}</div>
          <div className="field-hint" role="status">
            {appUpdate.status === "idle" && "Siphon has not checked for updates yet."}
            {appUpdate.status === "checking" && "Checking for a newer version…"}
            {appUpdate.status === "upToDate" && "This is the newest version."}
            {update && `Version ${update.version} is available. Siphon restarts to install it.`}
          </div>
        </div>
        {update ? (
          <Button
            ref={buttonRef}
            loading={appUpdate.status === "installing"}
            onClick={() => void install(update)}
          >
            {appUpdate.status === "failed" ? "Try again" : "Install and restart"}
          </Button>
        ) : (
          <Button ref={buttonRef} loading={appUpdate.status === "checking"} onClick={() => void check()}>
            Check for updates
          </Button>
        )}
      </div>
      {appUpdate.status === "installing" && (
        <div className="install-row">
          <UpdateProgress progress={appUpdate.progress} />
        </div>
      )}
      {appUpdate.status === "failed" && (
        <div className="install-row">
          <UpdateError message={appUpdate.message} />
        </div>
      )}
      {update?.notes && (
        <pre className="app-update__notes selectable" aria-label={`What’s new in ${update.version}`}>
          {update.notes}
        </pre>
      )}
    </div>
  );
}
