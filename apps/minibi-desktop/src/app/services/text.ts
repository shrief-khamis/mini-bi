/**
 * `text`, cut to `maxLength` characters and an ellipsis if it is longer.
 *
 * Counts code points, so an emoji is never cut in half.
 */
export function shorten(text: string, maxLength: number): string {
  const characters = Array.from(text);
  return characters.length <= maxLength ? text : `${characters.slice(0, maxLength).join("")}…`;
}
