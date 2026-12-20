/**
 * Launch full-screen kiosk mode for gate staff tablets.
 * Returns an empty string on success, or a user-facing fallback message when
 * the Fullscreen API is unavailable.
 */
// eslint-disable-next-line @typescript-eslint/naming-convention -- Public function name specified by the issue.
export async function launch_kiosk_mode(): Promise<string> {
  try {
    if (typeof document !== "undefined" && !document.fullscreenElement) {
      await document.documentElement.requestFullscreen();
    }
    return "";
  } catch {
    return "Full-screen is unavailable. The kiosk is ready in this tab.";
  }
}
