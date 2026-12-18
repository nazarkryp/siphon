import { useCallback } from "react";
import { api, type AppUpdate } from "../../api";
import { errorMessage } from "../../lib/errors";
import type { AppUpdateState } from "../../state/reducer";
import { useStore } from "../../state/store";

// React can run an effect twice in the same frame. This flag blocks the second check.
let checking = false;

/** Siphon's own update: the state, a check and an install. The state is shared by every caller. */
export function useAppUpdate() {
  const { state, dispatch } = useStore();

  const check = useCallback(async () => {
    if (checking) return;
    checking = true;
    dispatch({ type: "appUpdateCheckStarted" });
    try {
      dispatch({ type: "appUpdateChecked", update: await api.checkAppUpdate() });
    } catch (error) {
      dispatch({ type: "appUpdateCheckFailed", message: errorMessage(error) });
    } finally {
      checking = false;
    }
  }, [dispatch]);

  // On success Siphon restarts, so the call settles only when a step fails.
  const install = useCallback(
    async (update: AppUpdate) => {
      dispatch({ type: "appUpdateInstallStarted", update });
      try {
        await api.installAppUpdate();
      } catch (error) {
        dispatch({ type: "appUpdateInstallFailed", update, message: errorMessage(error) });
      }
    },
    [dispatch],
  );

  return { appUpdate: state.appUpdate, appVersion: state.appVersion, check, install };
}

/** The update that the user can install now: found by a check, or a failed install to try again. */
export function installableUpdate(state: AppUpdateState): AppUpdate | null {
  if (state.status === "available") return state.update;
  if (state.status === "failed") return state.update;
  return null;
}
