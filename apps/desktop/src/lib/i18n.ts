import en from './locales/en.json';
import ne from './locales/ne.json';
import hi from './locales/hi.json';

export type LocaleCode = 'ne' | 'en' | 'hi';

const catalogs: Record<LocaleCode, Record<string, string>> = { en, ne, hi };

export function t(lang: LocaleCode, key: string, fallback?: string): string {
  return catalogs[lang]?.[key] ?? catalogs.en?.[key] ?? fallback ?? key;
}

export const SUPPORTED_LOCALES: { code: LocaleCode; label: string }[] = [
  { code: 'ne', label: 'नेपाली (Nepali)' },
  { code: 'en', label: 'English' },
  { code: 'hi', label: 'हिन्दी (Hindi)' },
];
