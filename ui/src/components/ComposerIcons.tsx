/**
 * Иконки текстового поля (lucide, outline-штрих, stroke=currentColor):
 * скрепка файлов, молния, мозг, микрофон, отправка, квадрат «стоп» и группа
 * пользователей («командная работа»).
 * Единая серия для всех кнопок композера — цвет берётся из CSS-свойства color.
 */
import type { ReactNode } from "react";

function StrokeIcon({
  size = 16,
  name,
  children,
}: {
  size?: number;
  name: string;
  children: ReactNode;
}) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={2}
      strokeLinecap="round"
      strokeLinejoin="round"
      className={`lucide lucide-${name}`}
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

export function MicIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="mic">
      <path d="M12 19v3" />
      <path d="M19 10v2a7 7 0 0 1-14 0v-2" />
      <rect x="9" y="2" width="6" height="13" rx="3" />
    </StrokeIcon>
  );
}

export function PaperclipIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="paperclip">
      <path d="m16 6-8.414 8.586a2 2 0 0 0 2.829 2.829l8.414-8.586a4 4 0 1 0-5.657-5.657l-8.379 8.551a6 6 0 1 0 8.485 8.485l8.379-8.551" />
    </StrokeIcon>
  );
}

export function ZapIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="zap">
      <path d="M15.914 4a1.5 1.5 0 0 0-2.474-1.561l-9 9A1.5 1.5 0 0 0 5.5 14h4.002a.5.5 0 0 1 .471.666L8.086 20a1.5 1.5 0 0 0 2.475 1.56l9-9A1.5 1.5 0 0 0 18.5 10h-3.997a.5.5 0 0 1-.472-.667z" />
    </StrokeIcon>
  );
}

export function BrainIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="brain">
      <path d="M12 18V5" />
      <path d="M15 13a4.17 4.17 0 0 1-3-4 4.17 4.17 0 0 1-3 4" />
      <path d="M17.707 6.294A3 3 0 1 0 12 5a3 3 0 1 0-5.707 1.294" />
      <path d="M17.996 5.125a4 4 0 0 1 2.526 5.77" />
      <path d="M18 18a4 4 0 0 0 2-7.465" />
      <path d="M19.967 17.482a4 4 0 1 1-7.967.517 4 4 0 1 1-7.967-.517" />
      <path d="M6 18a4 4 0 0 1-2-7.465" />
      <path d="M6.004 5.125a4 4 0 0 0-2.526 5.77" />
    </StrokeIcon>
  );
}

/** «командная работа»: группа пользователей (lucide user-group) —
 *  переключатель суб-агентов в ряду кнопок композера. */
export function UserGroupIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="user-group">
      <path d="M17 21v-1a2 2 0 0 0-2-2H9a2 2 0 0 0-2 2v1" />
      <path d="M19 10h1a2 2 0 0 1 2 2v1" />
      <path d="M5 10H4a2 2 0 0 0-2 2v1" />
      <circle cx="12" cy="11" r="3" />
      <circle cx="18" cy="4" r="2" />
      <circle cx="6" cy="4" r="2" />
    </StrokeIcon>
  );
}

/** «режим подтверждений»: щит (lucide shield) — селектор уровня доступа
 *  в ряду кнопок композера: только чтение / запись в проекте / фулл. */
export function ShieldIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="shield">
      <path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z" />
    </StrokeIcon>
  );
}

export function SendIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="send">
      <path d="M10.03 15.76a3 3 0 0 0-1.8-1.8l-5.71-2.08a1 1 0 0 1 .1-1.8l17-7a1 1 0 0 1 1.3 1.3l-7 17a1 1 0 0 1-1.86-.04z" />
      <path d="M20.7 3.3 9.34 14.66" />
    </StrokeIcon>
  );
}

/** «стоп»: квадрат той же штриховой серии — остановка хода и запись. */
export function StopIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="square">
      <rect width="18" height="18" x="3" y="3" rx="2" />
    </StrokeIcon>
  );
}
