import catalog from "./languages.json";

export type LanguageOption = {
  id: string;
  label: string;
  aliases?: readonly string[];
};

export const languageOptions: readonly LanguageOption[] = catalog;

export function availableLanguageOptions(
  discovered: readonly LanguageOption[]
): readonly LanguageOption[] {
  if (!discovered.length) return languageOptions;
  const byId = new Map(languageOptions.map((language) => [language.id, language]));
  for (const language of discovered) {
    byId.set(language.id, { ...byId.get(language.id), ...language });
  }
  return [...byId.values()].sort((left, right) => {
    if (left.id === "plaintext") return -1;
    if (right.id === "plaintext") return 1;
    if (left.id === "auto") return -1;
    if (right.id === "auto") return 1;
    return left.label.localeCompare(right.label);
  });
}

const aliases = new Map<string, string>();
for (const language of languageOptions) {
  aliases.set(language.id, language.id);
  for (const alias of language.aliases ?? []) aliases.set(alias, language.id);
}

export function normalizeLanguage(value: string): string | undefined {
  return aliases.get(value.trim().toLowerCase());
}
