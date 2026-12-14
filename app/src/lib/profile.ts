import type { Key } from "./i18n";
import { dictionaries } from "./i18n";
import type { Profile } from "./types";

/** Translates a tag chip: known words come from the dictionary, everything else (SSD, NVMe, TRIM...) is shown as is. */
export function tagLabel(t: (k: Key) => string, tag: string): string {
  const k = ("tag_" + tag.replace(/[^A-Za-z0-9]+/g, "_").toLowerCase()) as Key;
  return k in dictionaries.es ? t(k) : tag;
}
export const adviceKey = (code: string) => ("adv_" + code) as Key;
export const findingKey = (code: string) => ("hf_" + code) as Key;
export const kindKey = (p?: Profile) => ("kind_" + (p?.kind ?? "unknown")) as Key;
export const isSolidState = (p?: Profile) => !!p && ["ssd", "nvme", "usb_flash", "sd_card"].includes(p.kind);
