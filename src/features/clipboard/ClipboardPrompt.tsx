import { useEffect, useId, useRef, useState } from "react";
import { api, events, type ClipboardPrompt } from "../../api";
import { Button } from "../../components/Button";
import { ClipboardIcon } from "../../components/icons";
import { errorMessage } from "../../lib/errors";
import { describeLink } from "../../lib/links";
import { useTheme } from "../../lib/theme";
import "./clipboard.css";

/** The window closes by itself after this time. The time stops while the mouse is on it. */
const CLOSE_AFTER_MS = 20_000;

/**
 * The clipboard prompt in its own small window in the bottom-right corner of the screen
 * (`clipboard.rs` makes the window). Add opens Add link in the main window.
 */
export function ClipboardPromptWindow() {
  const titleId = useId();
  const [prompt, setPrompt] = useState<ClipboardPrompt | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [hovered, setHovered] = useState(false);
  const remaining = useRef(CLOSE_AFTER_MS);
  const url = prompt?.url ?? null;
  useTheme(prompt?.theme ?? "system");

  useEffect(() => {
    // Subscribe first, so that a link copied during the load is not lost.
    const subscription = events
      .onClipboardLink((link) => {
        setError(null);
        setPrompt((current) => ({ theme: current?.theme ?? "system", url: link }));
      })
      .catch((e: unknown) => {
        setError(`Siphon cannot show newer links here: ${errorMessage(e)}`);
        return null;
      });
    let cancelled = false;
    api.getClipboardPrompt().then(
      (loaded) => {
        if (cancelled) return;
        // A link from the event is newer than the loaded one.
        setPrompt((current) => ({ theme: loaded.theme, url: current?.url ?? loaded.url }));
        if (!loaded.url) void api.closeClipboardPrompt();
      },
      (e: unknown) => setError(`Siphon could not load the copied link: ${errorMessage(e)}`),
    );
    return () => {
      cancelled = true;
      void subscription.then((unlisten) => unlisten?.());
    };
  }, []);

  // A new link starts the time again.
  useEffect(() => {
    remaining.current = CLOSE_AFTER_MS;
  }, [url]);

  useEffect(() => {
    if (!url || hovered || error) return;
    const started = Date.now();
    const timer = window.setTimeout(() => void api.closeClipboardPrompt(), remaining.current);
    return () => {
      window.clearTimeout(timer);
      remaining.current -= Date.now() - started;
    };
  }, [url, hovered, error]);

  function run(action: Promise<void>) {
    action.catch((e: unknown) => setError(errorMessage(e)));
  }

  if (!url) {
    return error ? (
      <section className="clipboard-prompt" role="alert">
        <div className="clipboard-prompt__error selectable">{error}</div>
        <div className="clipboard-prompt__actions">
          <Button onClick={() => run(api.closeClipboardPrompt())}>Close</Button>
        </div>
      </section>
    ) : null;
  }

  return (
    <section
      className="clipboard-prompt"
      role="dialog"
      aria-labelledby={titleId}
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
    >
      <div className="clipboard-prompt__content">
        <div className="clipboard-prompt__icon">
          <ClipboardIcon />
        </div>
        <div className="clipboard-prompt__text">
          <h2 className="clipboard-prompt__title" id={titleId}>
            Add this link to Siphon?
          </h2>
          <div className="clipboard-prompt__url selectable" title={url}>
            {url}
          </div>
          {error ? (
            <div className="clipboard-prompt__error selectable" role="alert" title={error}>
              {error}
            </div>
          ) : (
            <div className="clipboard-prompt__meta">Copied just now · {describeLink(url)}</div>
          )}
        </div>
      </div>
      <div className="clipboard-prompt__actions">
        <Button
          onClick={() => {
            void api.cancelPrefetch();
            run(api.closeClipboardPrompt());
          }}
        >
          Ignore
        </Button>
        <Button variant="primary" onClick={() => run(api.addClipboardLink(url))}>
          Add
        </Button>
      </div>
    </section>
  );
}
