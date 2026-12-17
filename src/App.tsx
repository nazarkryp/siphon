import { useEffect, useMemo, useState } from "react";
import { events } from "./api";
import { Button } from "./components/Button";
import { Notices } from "./components/Notices";
import { WindowBar } from "./components/WindowBar";
import { AlertCircleIcon, SpinnerIcon } from "./components/icons";
import { AddLinkDialog } from "./features/add-link/AddLinkDialog";
import { OptionsDialog } from "./features/queue/OptionsDialog";
import { QueueScreen } from "./features/queue/QueueScreen";
import { RemoveDialog } from "./features/queue/RemoveDialog";
import { SettingsDialog } from "./features/settings/SettingsDialog";
import { errorMessage } from "./lib/errors";
import { isMac } from "./lib/platform";
import { useTheme } from "./lib/theme";
import { DialogExitContext, DialogsContext, type DialogRequest } from "./state/dialogs";
import { StoreProvider, useNotify, useStore } from "./state/store";
import "./app.css";

function ActiveDialog({ request, onClose }: { request: DialogRequest; onClose: () => void }) {
  const { state } = useStore();
  switch (request.type) {
    case "addLink":
      return <AddLinkDialog url={request.url} onAdded={request.onAdded} onClose={onClose} />;
    case "settings":
      return <SettingsDialog focus={request.focus} onClose={onClose} />;
    case "options": {
      const download = state.downloads.find((d) => d.id === request.id);
      // The download can disappear while the dialog is open. Then there is nothing to edit.
      if (!download) return null;
      return <OptionsDialog download={download} onClose={onClose} />;
    }
    case "remove": {
      // Downloads can disappear while the dialog is open. Remove only the ones that are left.
      const downloads = state.downloads.filter((d) => request.ids.includes(d.id));
      if (downloads.length === 0) return null;
      return <RemoveDialog downloads={downloads} onClose={onClose} />;
    }
  }
}

// A new request remounts the dialog, so it starts with a fresh state and its enter animation.
const dialogKeys = new WeakMap<DialogRequest, number>();
let nextDialogKey = 0;
function dialogKey(request: DialogRequest): number {
  let key = dialogKeys.get(request);
  if (key === undefined) {
    key = nextDialogKey++;
    dialogKeys.set(request, key);
  }
  return key;
}

function LoadGate() {
  const { state, reload } = useStore();
  const notify = useNotify();
  const [dialog, setDialog] = useState<DialogRequest | null>(null);
  // A closing dialog stays mounted until its exit animation ends.
  const [closing, setClosing] = useState(false);
  const dialogs = useMemo(
    () => ({
      open: (request: DialogRequest) => {
        setClosing(false);
        setDialog(request);
      },
    }),
    [],
  );
  const exit = useMemo(() => ({ closing, onExited: () => setDialog(null) }), [closing]);
  useTheme(state.settings?.theme ?? "system");

  // Add in the clipboard prompt window (in the corner of the screen) opens Add link here.
  useEffect(() => {
    const subscription = events
      .onClipboardAdd((url) => dialogs.open({ type: "addLink", url }))
      .catch((error: unknown) => {
        notify("error", `Siphon cannot open copied links: ${errorMessage(error)}`);
        return null;
      });
    return () => void subscription.then((unlisten) => unlisten?.());
  }, [dialogs, notify]);

  if (state.load.status === "loading" && !state.settings) {
    return (
      <>
        <WindowBar />
        <div className="app-message" role="status">
          <SpinnerIcon spin />
          Loading downloads…
        </div>
      </>
    );
  }
  if (state.load.status === "error") {
    return (
      <>
        <WindowBar />
        <div className="app-message" role="alert">
          <AlertCircleIcon size="lg" className="app-message__icon" />
          <h1 className="app-message__title">Siphon could not load its state</h1>
          <p className="app-message__text selectable">{state.load.message}</p>
          <Button variant="primary" onClick={reload}>
            Try again
          </Button>
        </div>
      </>
    );
  }

  // The queue screen renders its own WindowBar, because the link form sits in it.
  return (
    <DialogsContext.Provider value={dialogs}>
      <QueueScreen />
      {dialog && (
        <DialogExitContext.Provider value={exit}>
          <ActiveDialog key={dialogKey(dialog)} request={dialog} onClose={() => setClosing(true)} />
        </DialogExitContext.Provider>
      )}
    </DialogsContext.Provider>
  );
}

export default function App() {
  return (
    <StoreProvider>
      <div className={isMac ? "app app--native-frame" : "app"}>
        <LoadGate />
        <Notices />
      </div>
    </StoreProvider>
  );
}
