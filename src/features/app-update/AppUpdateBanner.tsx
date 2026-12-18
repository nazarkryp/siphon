import { useEffect } from "react";
import { Banner } from "../../components/Banner";
import { Button } from "../../components/Button";
import { useDialogs } from "../../state/dialogs";
import { useAppData, useStore } from "../../state/store";
import { UpdateError, UpdateProgress } from "./UpdateProgress";
import { installableUpdate, useAppUpdate } from "./useAppUpdate";
import "./app-update.css";

/**
 * Offers a newer Siphon above the queue. Also runs the check at start when the setting is on.
 * A failed check shows only in Settings, so an offline start shows nothing here.
 */
export function AppUpdateBanner() {
  const { dispatch } = useStore();
  const dialogs = useDialogs();
  const { settings } = useAppData();
  const { appUpdate, check, install } = useAppUpdate();

  useEffect(() => {
    if (settings.checkAppUpdates && appUpdate.status === "idle") void check();
  }, [settings.checkAppUpdates, appUpdate.status, check]);

  const installing = appUpdate.status === "installing";
  const update = installing ? appUpdate.update : installableUpdate(appUpdate);
  if (!update || (appUpdate.status === "available" && appUpdate.dismissed)) return null;

  return (
    <div className="app-update-banner">
      <Banner
        tone="neutral"
        title={`Siphon ${update.version} is available`}
        live={!installing}
        onDismiss={appUpdate.status === "available" ? () => dispatch({ type: "appUpdateDismissed" }) : undefined}
        actions={
          <>
            <Button disabled={installing} onClick={() => dialogs.open({ type: "settings", focus: "updates" })}>
              What’s new
            </Button>
            <Button variant="primary" loading={installing} onClick={() => void install(update)}>
              {appUpdate.status === "failed" ? "Try again" : "Install and restart"}
            </Button>
          </>
        }
      >
        {appUpdate.status === "installing" ? (
          <UpdateProgress progress={appUpdate.progress} />
        ) : appUpdate.status === "failed" ? (
          <UpdateError message={appUpdate.message} />
        ) : (
          "Siphon restarts to install it. Running downloads continue after the restart."
        )}
      </Banner>
    </div>
  );
}
