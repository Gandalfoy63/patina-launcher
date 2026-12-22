import type { Language } from "@patina/bindings/Language";
import { createBundles, I18nProvider as SharedProvider } from "@patina/ui";
import type { ReactNode } from "react";
import englishSource from "./en.ftl?raw";
import frenchSource from "./fr.ftl?raw";

export type { Locale, Translate, TranslateArgs } from "@patina/ui";
export { resolveLocale, useI18n, useT } from "@patina/ui";

const BUNDLES = createBundles({ en: englishSource, fr: frenchSource });

export function I18nProvider({ language, children }: { language: Language; children: ReactNode }) {
  return (
    <SharedProvider bundles={BUNDLES} language={language}>
      {children}
    </SharedProvider>
  );
}
