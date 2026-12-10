import { onBeforeUnmount, watch, type Ref } from "vue";

const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]), textarea:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex="-1"])';

/**
 * Shared dialog behaviour: Escape closes, Tab cycles inside the dialog, and
 * focus returns to whatever was focused before it opened. Without this the
 * keyboard user's focus falls back to the document body every time a dialog
 * closes, and Tab wanders into the page behind the overlay.
 *
 * `close` is called on Escape; the dialog itself decides whether it may close
 * (e.g. while an uninstall is running). The root may be conditionally
 * rendered: focus moves in when it appears and is restored when it goes away.
 */
export function useDialog(root: Ref<HTMLElement | null>, close: () => void) {
  let previousFocus: HTMLElement | null = null;

  function onKeydown(event: KeyboardEvent) {
    const el = root.value;
    if (!el) return;

    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      close();
      return;
    }
    if (event.key !== "Tab") return;

    // Focus trap: wrap Tab/Shift+Tab inside the dialog.
    const focusable = Array.from(el.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(
      (item) => item.offsetParent !== null || item === document.activeElement,
    );
    if (!focusable.length) {
      event.preventDefault();
      el.focus();
      return;
    }
    const first = focusable[0];
    const last = focusable[focusable.length - 1];
    const active = document.activeElement;
    if (event.shiftKey && (active === first || !el.contains(active))) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && (active === last || !el.contains(active))) {
      event.preventDefault();
      first.focus();
    }
  }

  // The dialog element appears after setup (and may be v-if'ed), so focus is
  // driven by the ref instead of a one-shot onMounted hook.
  watch(root, (el, previous) => {
    if (el) {
      if (!previousFocus) previousFocus = document.activeElement as HTMLElement | null;
      // Move focus into the dialog so screen readers announce it.
      window.setTimeout(() => {
        const current = root.value;
        if (!current) return;
        const first = current.querySelector<HTMLElement>(FOCUSABLE);
        (first ?? current).focus();
      }, 0);
    } else if (previous) {
      previousFocus?.focus?.();
      previousFocus = null;
    }
  });

  window.addEventListener("keydown", onKeydown, true);
  onBeforeUnmount(() => {
    window.removeEventListener("keydown", onKeydown, true);
    if (root.value) previousFocus?.focus?.();
  });
}
