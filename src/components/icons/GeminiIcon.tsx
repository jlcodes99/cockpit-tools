import type { CSSProperties } from 'react';
import geminiIcon from '../../assets/icons/gemini-app.png';

interface GeminiIconProps {
  size?: number;
  className?: string;
  style?: CSSProperties;
}

export function GeminiIcon({ size = 20, className, style }: GeminiIconProps) {
  return (
    <img src={geminiIcon} width={size} height={size} className={className} style={style}
      alt="" aria-hidden="true" />
  );
}
