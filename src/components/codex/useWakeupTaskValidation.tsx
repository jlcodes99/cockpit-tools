import { useDialogFieldValidation } from '../../hooks/useDialogFieldValidation';

type TaskField = 'name' | 'accounts' | 'model' | 'reasoning' | 'weeklyDays' | 'quotaResetDelay' | 'accountStagger' | 'prompt' | 'crontab';

export function useWakeupTaskValidation(draft: unknown, open: boolean) {
  return useDialogFieldValidation<TaskField>(draft, open);
}
