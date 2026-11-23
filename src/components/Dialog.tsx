import {
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { isMac } from "../lib/platform";
import { DialogExitContext } from "../state/dialogs";
import { IconButton } from "./IconButton";
import { CloseIcon } from "./icons";

const EXIT_FALLBACK_MS = 600;

const FOCUSABLE =
  'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

interface DialogProps {
  title: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  size?: "sm" | "md" | "lg";
  /** Element to focus when the dialog opens. Default: the first control in the body. */
  initialFocusRef?: RefObject<HTMLElement | null>;
  /** A click outside the dialog calls onClose. */
  lightDismiss?: boolean;
}

/**
 * Modal dialog. Esc and the Close button call onClose. Focus goes back to the opener.
 * On macOS a dialog with a footer is a sheet: it hangs from the window bar, has no Close button
 * (Esc and the footer's Cancel close it, as in native macOS sheets) and shows the title in the body.
 */
export function Dialog({ title, onClose, children, footer, size = "md", initialFocusRef, lightDismiss = false }: DialogProps) {
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const onCloseRef = useRef(onClose);
  const initialFocus = useRef(initialFocusRef);
  const unmounted = useRef(false);
  // True when the pointer went down outside the dialog box. A text selection that starts inside
  // and ends outside must not close the dialog.
  const pressOutside = useRef(false);
  // A dialog without a footer has no Cancel button, so it keeps the header with the Close button.
  const sheet = isMac && footer != null;

  const exit = useContext(DialogExitContext);
  const closing = exit?.closing ?? false;
  const onExitedRef = useRef(exit?.onExited);

  useEffect(() => {
    onCloseRef.current = onClose;
    onExitedRef.current = exit?.onExited;
  });

  // The exit animation calls onExited when it ends. The timer is a fallback for the case where no
  // animation runs, for example in a hidden window.
  useEffect(() => {
    if (!closing) return;
    const timer = window.setTimeout(() => onExitedRef.current?.(), EXIT_FALLBACK_MS);
    // A sheet plays its enter animation backwards, so it leaves on the same path it came in.
    const enter = sheet ? ref.current?.getAnimations()[0] : undefined;
    if (enter) {
      enter.reverse();
      enter.finished.then(
        () => onExitedRef.current?.(),
        () => {},
      );
    }
    return () => window.clearTimeout(timer);
  }, [closing, sheet]);

  useLayoutEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    unmounted.current = false;
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (!dialog.open) dialog.showModal();
    const target =
      initialFocus.current?.current ??
      dialog.querySelector<HTMLElement>(`.dialog__body :is(${FOCUSABLE})`) ??
      dialog.querySelector<HTMLElement>(FOCUSABLE);
    target?.focus();
    return () => {
      unmounted.current = true;
      if (dialog.open) dialog.close();
      if (opener?.isConnected) opener.focus();
    };
  }, []);

  function onKeyDown(event: KeyboardEvent<HTMLDialogElement>) {
    if (event.key !== "Tab" || !ref.current) return;
    const focusable = [...ref.current.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
      (el) => el.offsetParent !== null,
    );
    if (focusable.length === 0) return;
    const first = focusable[0];
    const last = focusable[focusable.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  }

  function isOutside(event: { clientX: number; clientY: number }) {
    const box = ref.current?.getBoundingClientRect();
    if (!box) return false;
    return (
      event.clientX < box.left ||
      event.clientX > box.right ||
      event.clientY < box.top ||
      event.clientY > box.bottom
    );
  }

  return (
    <dialog
      ref={ref}
      className={`dialog dialog--${size}${sheet ? " dialog--sheet" : ""}${closing ? " dialog--closing" : ""}`}
      aria-labelledby={titleId}
      onKeyDown={onKeyDown}
      onAnimationEnd={(event) => {
        // The sheet's exit is handled by the reversed enter animation. Ignore the backdrop's events.
        if (closing && !sheet && event.target === event.currentTarget && !event.pseudoElement) {
          onExitedRef.current?.();
        }
      }}
      onPointerDown={(event) => {
        pressOutside.current = lightDismiss && event.target === ref.current && isOutside(event);
      }}
      onClick={(event) => {
        if (pressOutside.current && event.target === ref.current && isOutside(event)) {
          onCloseRef.current();
        }
        pressOutside.current = false;
      }}
      onCancel={(event) => {
        event.preventDefault();
        onCloseRef.current();
      }}
      onClose={(event) => {
        // The browser can close a modal dialog by force. Ignore the close that our cleanup causes.
        if (!unmounted.current && !event.currentTarget.open) onCloseRef.current();
      }}
    >
      {!sheet && (
        <header className="dialog__header">
          <h2 className="dialog__title" id={titleId}>
            {title}
          </h2>
          <IconButton label="Close" icon={<CloseIcon />} onClick={() => onCloseRef.current()} />
        </header>
      )}
      <div className="dialog__body">
        {sheet && (
          <h2 className="dialog__title dialog__title--body" id={titleId}>
            {title}
          </h2>
        )}
        {children}
      </div>
      {footer && <footer className="dialog__footer">{footer}</footer>}
    </dialog>
  );
}
