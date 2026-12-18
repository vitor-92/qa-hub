import type { Locale } from "@/i18n/config";
import type messages from "@messages/en.json";

// Makes translation keys and the locale type-checked across the app.
declare module "next-intl" {
  interface AppConfig {
    Locale: Locale;
    Messages: typeof messages;
  }
}
