/** Nom de salon textuel façon Discord, appliqué pendant la frappe : minuscules, espaces en tirets. */
export function channelName(s: string): string {
  return s.toLowerCase().replace(/\s+/g, "-").slice(0, 100);
}
