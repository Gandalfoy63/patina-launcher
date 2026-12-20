import type { Platform } from "@patina/bindings/Platform";
import type { Store } from "@patina/bindings/Store";
import type { Translate } from "../i18n/I18nProvider";

export const storeLabel = (t: Translate, store: Store) => t(`store-${store}`);
export const platformLabel = (t: Translate, platform: Platform) => t(`platform-${platform}`);
