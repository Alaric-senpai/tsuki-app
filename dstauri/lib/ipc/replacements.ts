import type { ReplacementOption } from "./bindings/ReplacementOption"
import { ipcCall } from "./client"

export type { ReplacementOption }

/** Search other sources for playable replacements and store them as options. */
export function fetchReplacementOptions(
  sourceUrl: string,
  title: string,
): Promise<ReplacementOption[]> {
  return ipcCall<ReplacementOption[]>("fetch_replacement_options", [], {
    sourceUrl,
    title,
  })
}

/** Options previously stored for a source URL. */
export function listReplacementOptions(
  sourceUrl: string,
): Promise<ReplacementOption[]> {
  return ipcCall<ReplacementOption[]>("list_replacement_options", [], {
    sourceUrl,
  })
}

/** Replace every episode using the option's source URL (user-initiated only). */
export function applyReplacementOption(optionId: number): Promise<number> {
  return ipcCall<number>("apply_replacement_option", 0, { optionId })
}

/** Add a user-supplied link as an option and apply it immediately. */
export function addCustomReplacement(
  sourceUrl: string,
  url: string,
  title?: string,
): Promise<ReplacementOption[]> {
  return ipcCall<ReplacementOption[]>("add_custom_replacement", [], {
    sourceUrl,
    url,
    title: title ?? null,
  })
}
