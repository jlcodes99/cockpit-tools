export function formatStorageSize(bytes: number, language: string, showChange = false): string {
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  const magnitude = Math.abs(bytes);
  const index = magnitude > 0 ? Math.min(4, Math.floor(Math.log(magnitude) / Math.log(1024))) : 0;
  const value = new Intl.NumberFormat(language, {
    maximumFractionDigits: 2,
    signDisplay: showChange ? 'exceptZero' : 'auto',
  }).format(bytes / 1024 ** index);
  return `${value} ${units[index]}`;
}
