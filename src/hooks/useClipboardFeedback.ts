import { useEffect, useRef, useState } from 'react';

/** Keep the result of the latest copy, never the copied value. */
export function useClipboardFeedback() {
  const request = useRef(0);
  const [result, setResult] = useState<{ item: string; ok: boolean } | null>(null);
  useEffect(() => () => { request.current++; }, []);
  useEffect(() => {
    if (!result?.ok) return;
    const timer = window.setTimeout(() => setResult(null), 1200);
    return () => window.clearTimeout(timer);
  }, [result]);

  async function copy(item: string, text: string) {
    const attempt = ++request.current;
    setResult(null);
    let ok = false;
    try {
      await navigator.clipboard.writeText(text);
      ok = true;
    } catch {
      // Callers display a localized error. Clipboard exceptions may carry
      // sensitive content and must not be included in that message.
    }
    if (attempt !== request.current) return;
    setResult({ item, ok });
    return ok;
  }

  return { copy, copied: result?.ok ? result.item : null, failed: result?.ok === false };
}
