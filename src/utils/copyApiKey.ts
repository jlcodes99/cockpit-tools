/** Older WebViews may deny the Clipboard API but support copying a selection. */
export async function copyApiKey(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const previous = document.activeElement;
    const field = document.createElement('textarea');
    field.readOnly = true;
    field.className = 'apikey-fun-copy-source';
    field.value = text;
    try {
      document.body.appendChild(field);
      field.select();
      return document.execCommand('copy');
    } catch {
      return false;
    } finally {
      field.value = '';
      field.remove();
      if (previous instanceof HTMLElement && previous.isConnected) previous.focus({ preventScroll: true });
    }
  }
}
