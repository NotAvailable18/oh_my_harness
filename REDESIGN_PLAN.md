# Редизайн Moh UI в Material Design 3

## Обзор

Переходим с текущего glass/acrylic стиля на **Material Design 3** с сохранением темной цветовой схемы (индиго/слейт).

### Ключевые принципы Material Design 3:
- **Контрастность**: яркие элементы на темном фоне
- **Иерархия**: размеры, цвета, возвышение элементов
- **Анимация**: плавные переходы, feedback при взаимодействии
- **Компактность**: красивые карточки, чипсы, таблицы
- **Икон системность**: Material Icons (24px, 20px сетка)

---

## Вкладки и структура UI

### Основная структура (из дизайн-планов):

1. **Главная (Dashboard)** - обзор системы
   - Статистика (RAM, VRAM)
   - Быстрые действия (Play, Stop, Refresh, Settings)
   - Активные процессы
   - Последние события

2. **Запуски (Sessions)** - история чатов
   - Список сессий проекта
   - Фильтр по статусу
   - Поиск

3. **Модели (Models)** - управление моделями
   - Таблица моделей
   - Статусы (активна, остановлена)
   - Быстрые действия

4. **Плагины (Plugins)** - управление расширениями
   - Список плагинов
   - Переключение вкл/выкл
   - Версии

5. **Заметки (Notes)** - глобальные заметки
   - Список заметок
   - Теги
   - Поиск

6. **Настройки (Settings)** - конфигурация
   - Общие настройки
   - Языки, тема
   - Интеграции

7. **Чат (Chat)** - главный рабочий экран
   - История сообщений
   - Поле ввода с файлами
   - Инструменты, MCP, План, Код

---

## Material Design 3 Цветовая палитра

```css
/* Primary (Индиго) */
--md-primary: #6366f1;           /* основной цвет */
--md-primary-container: #4f46e5; /* контейнер первичный */
--md-on-primary: #ffffff;        /* текст на первичном */

/* Secondary (Фиолет) */
--md-secondary: #8b5cf6;
--md-secondary-container: #7c3aed;
--md-on-secondary: #ffffff;

/* Tertiary (Голубой) */
--md-tertiary: #06b6d4;
--md-tertiary-container: #0891b2;
--md-on-tertiary: #ffffff;

/* Neutral (Серый/Слейт) */
--md-background: #121212;        /* фон окна */
--md-surface: #1e1e2e;           /* фон панелей */
--md-surface-dim: #0f0f1d;
--md-surface-bright: #2a2a3e;
--md-surface-container: #27273a;
--md-surface-container-high: #35354d;
--md-surface-container-highest: #3f3f54;

/* On (текст на фоне) */
--md-on-background: #e8e7f1;
--md-on-surface: #e8e7f1;
--md-on-surface-variant: #c4c3d8;

/* Status colors */
--md-error: #ef5350;
--md-warning: #ffa726;
--md-success: #66bb6a;
--md-info: #29b6f6;

/* Outline */
--md-outline: #79747e;
--md-outline-variant: #49454e;
```

---

## Компоненты Material Design

### 1. Buttons (Кнопки)

**Типы:**
- **Filled Button** (основная кнопка с фоном)
- **Outlined Button** (с границей, без фона)
- **Text Button** (только текст)
- **Elevated Button** (с тенью)
- **Tonal Button** (мягкий цвет)

```css
/* Filled Button */
.md-btn-filled {
  background: var(--md-primary);
  color: var(--md-on-primary);
  border: none;
  border-radius: 100px;
  padding: 0.5rem 1.5rem;
  font-weight: 500;
  font-size: 0.875rem;
  cursor: pointer;
  transition: all 0.2s ease;
  text-transform: uppercase;
  letter-spacing: 0.5px;
}

.md-btn-filled:hover {
  box-shadow: 0 2px 4px rgba(99, 102, 241, 0.3);
  opacity: 0.95;
}

.md-btn-filled:active {
  transform: scale(0.98);
}
```

### 2. Cards (Карточки)

```css
.md-card {
  background: var(--md-surface-container);
  border-radius: 0.75rem;
  padding: 1.5rem;
  border: 1px solid var(--md-outline-variant);
  transition: all 0.2s ease;
}

.md-card:hover {
  background: var(--md-surface-container-high);
  box-shadow: 0 4px 12px rgba(0, 0, 0, 0.15);
}
```

### 3. Tabs (вкладки)

```css
.md-tabs {
  display: flex;
  border-bottom: 1px solid var(--md-outline-variant);
  gap: 0;
}

.md-tab {
  padding: 1rem 1.5rem;
  color: var(--md-on-surface-variant);
  border: none;
  background: transparent;
  cursor: pointer;
  position: relative;
  font-weight: 500;
  transition: color 0.2s ease;
}

.md-tab.active {
  color: var(--md-primary);
}

.md-tab.active::after {
  content: "";
  position: absolute;
  bottom: 0;
  left: 0;
  right: 0;
  height: 3px;
  background: var(--md-primary);
}
```

### 4. Chips (Чипсы)

```css
.md-chip {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  background: var(--md-surface-container-high);
  border: 1px solid var(--md-outline-variant);
  border-radius: 100px;
  padding: 0.4rem 1rem;
  font-size: 0.75rem;
  color: var(--md-on-surface);
  cursor: pointer;
  transition: all 0.2s ease;
}

.md-chip:hover {
  background: var(--md-surface-container-highest);
}

.md-chip.selected {
  background: var(--md-primary-container);
  color: var(--md-on-primary);
  border-color: var(--md-primary);
}
```

### 5. Text Fields (Поля ввода)

```css
.md-text-field {
  position: relative;
  display: flex;
  flex-direction: column;
}

.md-text-field input {
  background: var(--md-surface-container);
  border: 1px solid var(--md-outline);
  border-radius: 0.5rem;
  color: var(--md-on-surface);
  padding: 0.75rem 1rem;
  font-size: 0.875rem;
  transition: border-color 0.2s ease;
}

.md-text-field input:focus {
  outline: none;
  border-color: var(--md-primary);
  box-shadow: inset 0 0 0 2px rgba(99, 102, 241, 0.1);
}

.md-text-field label {
  font-size: 0.75rem;
  color: var(--md-on-surface-variant);
  margin-bottom: 0.25rem;
  font-weight: 500;
}
```

---

## Вкладки: Компоненты для реализации

### Top Navigation Tabs
Расположены горизонтально в верхней части (Chat, Проекты, etc.)

### Bottom Navigation (для мобильной)
4-5 элементов для быстрого доступа

---

## Шаг за шагом реализация

1. **Обновить `styles.css`** с Material Design 3 переменными
2. **Создать компоненты:**
   - `components/MdButton.tsx`
   - `components/MdCard.tsx`
   - `components/MdTabs.tsx`
   - `components/MdChip.tsx`
   - `components/MdTextField.tsx`
3. **Переделать основные экраны:**
   - Dashboard
   - Sidebar (навигация)
   - Chat (форма ввода)
   - Settings
4. **Добавить иконки Material Icons**
5. **Тестирование и оптимизация**

---

## Файлы к изменению

- `ui/src/styles.css` - глобальные стили
- `ui/src/main.tsx` - импорт Material icons
- `ui/src/App.tsx` - основная разметка
- `ui/src/components/Sidebar.tsx`
- `ui/src/components/Chat.tsx`
- `ui/src/components/Dashboard.tsx`
- `ui/src/components/Settings.tsx`
- Новые компоненты Material Design

