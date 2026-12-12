import { holdNavigation } from "../navigation";
import { onDestroy } from "svelte";

type PageLoadCallbacks<T> = {
  success: (value: T) => void;
  failure: (reason: unknown) => void;
  settled?: () => void;
};

/**
 * Coordinates replaceable page requests with the active navigation.
 * Superseded requests may finish, but cannot publish data, errors, or loading
 * state into the current page.
 */
export function createPageLoader(registerDisposal: (dispose: () => void) => void = onDestroy) {
  let active: (() => void) | undefined;
  let lifecycle: "active" | "disposed" = "active";
  let initialNavigationRelease: (() => void) | undefined = holdNavigation();

  function dispose(): void {
    lifecycle = "disposed";
    initialNavigationRelease?.();
    initialNavigationRelease = undefined;
    active?.();
  }

  registerDisposal(dispose);

  function load<T>(request: () => Promise<T>, callbacks: PageLoadCallbacks<T>): () => void {
    if (lifecycle === "disposed") return () => {};
    const releaseNavigation = initialNavigationRelease ?? holdNavigation();
    initialNavigationRelease = undefined;
    // Take the replacement hold before retiring its predecessor so the
    // navigation never becomes ready between the two requests.
    active?.();
    const cancel = () => {
      if (active !== cancel) return;
      active = undefined;
      releaseNavigation();
    };
    active = cancel;
    async function run() {
      try {
        const value = await request();
        if (active === cancel) callbacks.success(value);
      } catch (reason) {
        if (active === cancel) callbacks.failure(reason);
      } finally {
        try {
          if (active === cancel) callbacks.settled?.();
        } finally {
          cancel();
        }
      }
    }
    void run();
    return cancel;
  }

  return { load, dispose };
}
