// Service colour squares. Red / orange / yellow are kept for urgency only, so the palette
// avoids them. Colour comes from a hash of the name, so it stays the same across runs.
const PALETTE = [
  "#6D5AE6", "#0E9B8A", "#1F4FD1", "#C2307A", "#0E7490", "#4D7C0F",
  "#7C3AED", "#475569", "#2563EB", "#0F766E", "#9D4EDD", "#3F6212",
];

export function serviceColor(name: string): string {
  let h = 0;
  for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) >>> 0;
  return PALETTE[h % PALETTE.length];
}

export function initials(name: string | null | undefined): string {
  if (!name) return "?";
  const parts = name.trim().split(/\s+/);
  const a = parts[0]?.[0] ?? "";
  const b = parts.length > 1 ? parts[parts.length - 1][0] : parts[0]?.[1] ?? "";
  return (a + b).toUpperCase();
}
