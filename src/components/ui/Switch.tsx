import type { InputHTMLAttributes } from 'react';

type NativeInputProps = Omit<InputHTMLAttributes<HTMLInputElement>, 'type' | 'role'>;

export interface SwitchProps extends NativeInputProps {
  /** Extra classes applied to the wrapping label (page-specific switch skins). */
  labelClassName?: string;
  /** Extra classes applied to the visual slider track. */
  sliderClassName?: string;
}

/**
 * Shared toggle switch built on the global `.switch` / `.slider` styles.
 * Keeps the native checkbox for keyboard and form semantics while exposing a switch role.
 */
export function Switch({ labelClassName, sliderClassName, ...inputProps }: SwitchProps) {
  return (
    <label className={labelClassName ? `switch ${labelClassName}` : 'switch'}>
      <input type="checkbox" role="switch" {...inputProps} />
      <span
        className={sliderClassName ? `slider ${sliderClassName}` : 'slider'}
        aria-hidden="true"
      />
    </label>
  );
}
