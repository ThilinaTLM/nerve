/**
 * Why a new custom provider cannot take `id`. Saving under a used id would
 * replace that provider's URL and send its stored key there.
 */
export function takenProviderId(
  id: string,
  taken: readonly { id: string; name: string }[],
): string | undefined {
  const used = taken.find((provider) => provider.id === id);
  return used
    ? `“${id}” is already used by ${used.name}. Choose another id.`
    : undefined;
}
