// Import writes may finish after closing the dialog. Their feedback and delayed
// close belong to the original form, even if the same tab was opened again.
export function createAddDialogSession(
  setStatus: (status: 'success' | 'error') => void,
  setMessage: (message: string) => void,
  onBackgroundError: (message: string) => void,
) {
  let generation = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  function reset() {
    generation += 1;
    clearTimeout(timer);
    timer = undefined;
  }

  function begin() {
    reset();
    const id = generation;
    const isCurrent = () => id === generation;
    return {
      isCurrent,
      error(message: string) {
        if (!isCurrent()) return onBackgroundError(message);
        setStatus('error');
        setMessage(message);
      },
      success(message: string, close?: () => void) {
        if (!isCurrent()) return;
        setStatus('success');
        setMessage(message);
        if (close) timer = setTimeout(() => {
          if (isCurrent()) close();
        }, 1200);
      },
    };
  }
  return { begin, reset };
}

export type AddDialogAttempt = ReturnType<ReturnType<typeof createAddDialogSession>['begin']>;
