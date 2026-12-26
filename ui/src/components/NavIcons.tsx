/**
 * Иконки навигации сайдбара (lucide, outline-штрих, stroke=currentColor):
 * дом, папка-канбан, список задач, заметки, бот-сообщение, группа пользователей, сервер-шестерёнка.
 * Единая серия с иконками композера — цвет берётся из CSS-свойства color.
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

/** «Главная» — дом (lucide house). */
export function HomeIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="house">
      <path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8" />
      <path d="M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
    </StrokeIcon>
  );
}

/** «Проекты» — папка-канбан (lucide folder-kanban). */
export function ProjectsIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="folder-kanban">
      <path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.93a2 2 0 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2" />
      <path d="M8 10v4" />
      <path d="M12 10v2" />
      <path d="M16 10v6" />
    </StrokeIcon>
  );
}

/** «Задачи» — список с галочками (lucide list-todo). */
export function TodoIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="list-todo">
      <path d="M13 5h8" />
      <path d="M13 12h8" />
      <path d="M13 19h8" />
      <path d="m3 17 2 2 4-4" />
      <rect x="3" y="4" width="6" height="6" rx="1" />
    </StrokeIcon>
  );
}

/** «Заметки» — буфер с ручкой (lucide clipboard-pen-line). */
export function NotesIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="clipboard-pen-line">
      <rect width="8" height="4" x="8" y="2" rx="1" />
      <path d="M8 4H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-.5" />
      <path d="M16 4h2a2 2 0 0 1 1.73 1" />
      <path d="M8 18h1" />
      <path d="M21.378 12.626a1 1 0 0 0-3.004-3.004l-4.01 4.012a2 2 0 0 0-.506.854l-.837 2.87a.5.5 0 0 0 .62.62l2.87-.837a2 2 0 0 0 .854-.506z" />
    </StrokeIcon>
  );
}

/** «Ассистент» — бот в сообщении (lucide bot-message-square). */
export function SecretaryIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="bot-message-square">
      <path d="M12 6V2H8" />
      <path d="M15 11v2" />
      <path d="M2 12h2" />
      <path d="M20 12h2" />
      <path d="M20 16a2 2 0 0 1-2 2H8.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 4 20.286V8a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2z" />
      <path d="M9 11v2" />
    </StrokeIcon>
  );
}

/** «Суб-агенты» — группа пользователей (lucide user-round-group). */
export function SubagentsIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="user-round-group">
      <path d="M17 21a5 5 0 0 0-10 0" />
      <path d="M22 10.5a3.5 3.5 0 0 0-5.507-2.868" />
      <path d="M7.507 7.632A3.5 3.5 0 0 0 2 10.5" />
      <circle cx="12" cy="13" r="3" />
      <circle cx="18.5" cy="4.5" r="2.5" />
      <circle cx="5.5" cy="4.5" r="2.5" />
    </StrokeIcon>
  );
}

/** «Настройки» — сервер с шестерёнкой (lucide server-cog). */
export function SettingsIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="server-cog">
      <path d="m10.852 14.772-.383.923" />
      <path d="M13.148 14.772a3 3 0 1 0-2.296-5.544l-.383-.923" />
      <path d="m13.148 9.228.383-.923" />
      <path d="m13.53 15.696-.382-.924a3 3 0 1 1-2.296-5.544" />
      <path d="m14.772 10.852.923-.383" />
      <path d="m14.772 13.148.923.383" />
      <path d="M4.5 10H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-.5" />
      <path d="M4.5 14H4a2 2 0 0 0-2 2v4a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-4a2 2 0 0 0-2-2h-.5" />
      <path d="M6 18h.01" />
      <path d="M6 6h.01" />
      <path d="m9.228 10.852-.923-.383" />
      <path d="m9.228 13.148-.923.383" />
    </StrokeIcon>
  );
}

/** шеврон раскрытия выпадающих списков шапки (lucide chevron-down):
 *  при открытом списке поворачивается на 180° (см. .pill.open .chev). */
export function ChevronDownIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="chevron-down">
      <path d="m6 9 6 6 6-6" />
    </StrokeIcon>
  );
}

/** «MCP & скилы» — штепсель (lucide plug): подключение внешних инструментов. */
export function PlugIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="plug">
      <path d="M12 22v-5" />
      <path d="M9 8V2" />
      <path d="M15 8V2" />
      <path d="M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8z" />
    </StrokeIcon>
  );
}

/** корзина (lucide trash): удаление карточки сервера или скила */
export function TrashIcon({ size }: { size?: number }) {
  return (
    <StrokeIcon size={size} name="trash">
      <path d="M10 11v6" />
      <path d="M14 11v6" />
      <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" />
      <path d="M3 6h18" />
      <path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />
    </StrokeIcon>
  );
}
