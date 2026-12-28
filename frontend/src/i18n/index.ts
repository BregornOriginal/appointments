import { esAR, type TranslationDictionary } from "./es-AR";

export type SupportedLocale = "es-AR";

export const DEFAULT_LOCALE: SupportedLocale = "es-AR";

const dictionaries: Record<SupportedLocale, TranslationDictionary> = {
  "es-AR": esAR
};

export function getDictionary(
  locale: SupportedLocale = DEFAULT_LOCALE
): TranslationDictionary {
  return dictionaries[locale] ?? esAR;
}
