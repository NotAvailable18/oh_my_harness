# Material Design 3 — Quick Reference Шпаргалка

Быстрый справочник для разработчика при переделке компонентов.

---

## 🎨 Основные цвета (копируй-вставляй)

```css
/* Primary (главный цвет) */
background: var(--md-primary);              /* #6366f1 */
color: var(--md-on-primary);               /* #ffffff */

/* Surfaces (фоны) */
background: var(--md-surface);              /* #1a1a2e */
background: var(--md-surface-container);    /* #1f1f33 */
background: var(--md-surface-container-high); /* #2a2a40 */

/* Text */
color: var(--md-on-surface);                /* #e8e7f1 */
color: var(--md-on-surface-variant);       /* #c4c3d8 */

/* Status */
color: var(--md-error);                    /* #f54c4f */
color: var(--md-success);                  /* #66bb6a */
color: var(--md-warning);                  /* #ffa726 */
```

---

## 🔘 Buttons (быстрые примеры)

### Filled Button (основная)
```html
<button class="md-btn md-btn-filled">Save</button>
```

### Outlined Button (вторичная)
```html
<button class="md-btn-outlined">Cancel</button>
```

### Text Button (мин)
```html
<button class="md-btn-text">Learn More</button>
```

### FAB (плавающая)
```html
<button class="md-fab">+</button>
```

### Icon Button
```html
<button class="md-icon-btn">🔍</button>
```

---

## 🎴 Cards (варианты)

```html
<!-- Outlined (default) -->
<div class="md-card">Content</div>

<!-- Filled -->
<div class="md-card md-card-filled">Content</div>

<!-- Elevated -->
<div class="md-card md-card-elevated">Content</div>
```

---

## 📑 Tabs (структура)

```html
<div class="md-tabs">
  <button class="md-tab active">Active</button>
  <button class="md-tab">Inactive</button>
</div>

<div class="md-tab-panel active">Panel 1</div>
<div class="md-tab-panel">Panel 2</div>
```

---

## 🏷️ Chips

```html
<div class="md-chip">Normal</div>
<div class="md-chip selected">Selected</div>
<div class="md-chip outlined">Outlined</div>
```

---

## 📋 Lists

```html
<div class="md-list-item">
  <div class="md-list-item-icon">📄</div>
  <div class="md-list-item-text">
    <div class="md-list-item-primary">Title</div>
    <div class="md-list-item-secondary">Subtitle</div>
  </div>
</div>
```

---

## 🎞️ Transitions (для анимаций)

```css
transition: all var(--md-transition-short);    /* 150ms - быстро */
transition: all var(--md-transition-medium);   /* 250ms - нормально */
transition: all var(--md-transition-long);     /* 350ms - модалы */
```

---

## 🎁 Shadows (возвышение)

```css
box-shadow: var(--md-shadow-1);  /* Тонкая */
box-shadow: var(--md-shadow-2);  /* Небольшая */
box-shadow: var(--md-shadow-3);  /* Средняя */
box-shadow: var(--md-shadow-4);  /* Выраженная */
box-shadow: var(--md-shadow-5);  /* Глубокая */
```

---

## 🔄 Hover / Active / Focus состояния

```css
/* Button hover */
.md-btn:hover {
  box-shadow: var(--md-shadow-2);
  opacity: 0.95;
}

/* Button active */
.md-btn:active {
  transform: scale(0.98);
}

/* Card clickable */
.md-card.clickable:hover {
  background: var(--md-surface-container-high);
  box-shadow: var(--md-shadow-2);
}

/* Text input focus */
input:focus {
  outline: none;
  border-color: var(--md-primary);
  box-shadow: 0 0 0 2px rgba(99, 102, 241, 0.1);
}
```

---

## 📐 Border Radius (shape tokens)

```css
border-radius: var(--md-shape-xs);    /* 0.25rem - 4px */
border-radius: var(--md-shape-sm);    /* 0.5rem - 8px */
border-radius: var(--md-shape);       /* 0.75rem - 12px (default) */
border-radius: var(--md-shape-lg);    /* 1rem - 16px */
border-radius: var(--md-shape-full);  /* 9999px - круглое */
```

---

## 🧵 Padding / Spacing (рекомендуемые)

```css
/* Padding по умолчанию */
padding: 1rem;         /* Среднее */
padding: 1.5rem;       /* Большое */
padding: 0.75rem;      /* Маленькое */

/* Gap в flexbox */
gap: 0.5rem;          /* Плотно */
gap: 1rem;            /* Нормально */
gap: 1.5rem;          /* Свободно */
```

---

## 🎯 Часто используемые комбинации

### Card + List
```html
<div class="md-card">
  <div class="md-list-item">Item 1</div>
  <div class="md-list-item">Item 2</div>
</div>
```

### Button Group
```html
<div class="flex gap-2">
  <button class="md-btn-outlined">Cancel</button>
  <button class="md-btn-filled">Save</button>
</div>
```

### Input + Label
```html
<div class="space-y-2">
  <label class="text-xs font-semibold uppercase text-[var(--md-on-surface-variant)]">
    Your Name
  </label>
  <input
    type="text"
    class="w-full px-4 py-2 rounded-lg bg-[var(--md-surface-container)] border border-[var(--md-outline)] text-[var(--md-on-surface)]"
  />
</div>
```

---

## 🚀 Быстрый чеклист при переделке компонента

- [ ] Заменены все `background` на `var(--md-*)`
- [ ] Заменены все `color` на `var(--md-*)`
- [ ] Добавлены `transition` из Material tokens
- [ ] Hover состояния используют `var(--md-shadow-*)`
- [ ] Используются правильные `border-radius` (shape tokens)
- [ ] Текст использует `--md-on-surface` или `--md-on-surface-variant`
- [ ] Outline / borders используют `--md-outline`
- [ ] Active/selected использует `--md-primary` и `--md-primary-container`
- [ ] Удалены старые hex цвета
- [ ] Проверены анимации / transitions

---

## 🔗 React Компоненты (быстрый импорт)

```tsx
import { MdButton } from '@/components/MdButton';
import { MdCard } from '@/components/MdCard';
import { MdTabs, MdTab, MdTabPanel, useMdTabs } from '@/components/MdTabs';
import { MdChip } from '@/components/MdChip';
import { MdListItem, MdList } from '@/components/MdListItem';
```

---

## 📂 Основные файлы

```
ui/src/material-design.css      ← Все стили (import в main.tsx)
ui/src/components/MdButton.tsx
ui/src/components/MdCard.tsx
ui/src/components/MdTabs.tsx
ui/src/components/MdChip.tsx
ui/src/components/MdListItem.tsx
```

---

## 🎓 Примеры полных компонентов

Смотри: `COMPONENT_EXAMPLES.tsx`

Там готовые примеры:
- Dashboard
- Sidebar  
- Chat
- Settings

Просто копируй, адаптируй под свою логику и вставляй!

---

## 💡 Pro Tips

1. **Tailwind-like approach**: Используй inline classes через `className`
2. **CSS Variables**: Все цвета в CSS переменных, легко менять тему
3. **Consistency**: Если меняешь что-то в одном месте, проверь везде
4. **Mobile-first**: Material Design хорошо смотрится на мобильных
5. **Accessibility**: Используй `aria-*` атрибуты, `:focus-visible` классы

---

## 🔴 Что ИЗБЕГАЙ

❌ Не используй старые цвета (#7c6cf0, #2c2c42, etc)
❌ Не используй `box-shadow: 0 10px 30px rgba(6, 6, 14, 0.4);` (старый стиль)
❌ Не забывай про `transition` при взаимодействии
❌ Не используй жесткие пиксельные значения (rem или %)
❌ Не игнорируй focus состояния (accessibility!)

---

## 🟢 Что ДЕЛАЙ

✅ Копируй примеры из COMPONENT_EXAMPLES.tsx
✅ Используй var(--md-*) переменные везде
✅ Добавляй transitions для интерактивности
✅ Проверяй hover/focus/active состояния
✅ Тестируй на разных разрешениях (1366, 1920, 2K)
✅ Запускай проект локально и проверяй визуально

---

## 📞 Быстрая помощь

**Q: Какой цвет использовать для текста?**
A: `color: var(--md-on-surface);` для основного, `var(--md-on-surface-variant);` для вторичного

**Q: Как сделать кнопку красной (error)?**
A: `background: var(--md-error);` + `color: var(--md-on-error);`

**Q: Как добавить тень к элементу?**
A: `box-shadow: var(--md-shadow-2);` (выбери 1-5 по интенсивности)

**Q: Как сделать плавный переход?**
A: `transition: all var(--md-transition-short);` (или medium/long)

**Q: Где взять Material Icons?**
A: Используй emoji пока (или установи @mui/icons-material)

---

## 📊 Версия

- **Material Design:** v3
- **Date:** 2024-12-18
- **Status:** Готово к использованию ✅
- **Last Update:** Foundation complete, Components ready

---

**Happy Redesigning!** 🚀
