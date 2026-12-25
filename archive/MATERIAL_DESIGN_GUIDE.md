# Material Design 3 Components Guide

## Компоненты React для Material Design 3 в Moh UI

Этот guide описывает как использовать новые Material Design компоненты в проекте.

---

## 1. MdButton (Кнопки)

### Использование:

```tsx
import { MdButton } from '@/components/MdButton';

// Filled button (основная)
<MdButton variant="filled">Click me</MdButton>

// Outlined button (вторичная)
<MdButton variant="outlined">Cancel</MdButton>

// Text button (минимальная)
<MdButton variant="text">Learn more</MdButton>

// Tonal button (мягкая цветная)
<MdButton variant="tonal">Save</MdButton>

// FAB (плавающая кнопка действия)
<MdButton variant="fab" icon={<span>+</span>}>
  New
</MdButton>

// FAB расширенная
<MdButton variant="fab" extended icon={<span>+</span>}>
  New Project
</MdButton>
```

### Props:

- `variant`: 'filled' | 'outlined' | 'text' | 'tonal' | 'fab' (default: 'filled')
- `size`: 'small' | 'medium' | 'large' (default: 'medium')
- `extended`: boolean (для FAB)
- `icon`: React.ReactNode
- `disabled`: boolean
- Все стандартные button props

---

## 2. MdCard (Карточки)

### Использование:

```tsx
import { MdCard } from '@/components/MdCard';

// Outlined card (default)
<MdCard variant="outlined">
  <h3>Card Title</h3>
  <p>Card content</p>
</MdCard>

// Filled card
<MdCard variant="filled">Content</MdCard>

// Elevated card (с тенью)
<MdCard variant="elevated" clickable>
  Clickable card
</MdCard>
```

### Props:

- `variant`: 'elevated' | 'filled' | 'outlined' (default: 'outlined')
- `clickable`: boolean (добавляет hover эффект)
- Все стандартные div props

---

## 3. MdTabs (Вкладки)

### Использование:

```tsx
import { MdTabs, MdTab, MdTabPanel, useMdTabs } from '@/components/MdTabs';

function MyComponent() {
  const { value, setValue } = useMdTabs('tab1');

  return (
    <>
      <MdTabs>
        <MdTab
          value="tab1"
          active={value === 'tab1'}
          onClick={() => setValue('tab1')}
        >
          Chat
        </MdTab>
        <MdTab
          value="tab2"
          active={value === 'tab2'}
          onClick={() => setValue('tab2')}
        >
          Settings
        </MdTab>
      </MdTabs>

      <MdTabPanel value="tab1" active={value === 'tab1'}>
        Chat content
      </MdTabPanel>
      <MdTabPanel value="tab2" active={value === 'tab2'}>
        Settings content
      </MdTabPanel>
    </>
  );
}
```

---

## 4. MdChip (Чипсы)

### Использование:

```tsx
import { MdChip } from '@/components/MdChip';

// Simple chip
<MdChip>Tag</MdChip>

// Selected chip
<MdChip selected>Active Tag</MdChip>

// Outlined chip
<MdChip variant="outlined">Filter</MdChip>

// With icon and delete
<MdChip icon={<span>✓</span>} onDelete={() => console.log('deleted')}>
  Approved
</MdChip>
```

### Props:

- `variant`: 'filled' | 'outlined' (default: 'filled')
- `selected`: boolean
- `icon`: React.ReactNode
- `onDelete`: () => void

---

## 5. MdListItem & MdList (Списки)

### Использование:

```tsx
import { MdList, MdListItem } from '@/components/MdListItem';

<MdList>
  <MdListItem
    icon={<span>🏠</span>}
    primary="Home"
    secondary="Welcome to dashboard"
    onClick={() => navigate('/')}
  />
  
  <MdListItem
    icon={<span>⚙️</span>}
    primary="Settings"
    trailing={<span>→</span>}
  />
  
  <MdListItem selected>
    <span>Selected item</span>
  </MdListItem>
</MdList>
```

### Props (MdListItem):

- `icon`: React.ReactNode
- `primary`: React.ReactNode
- `secondary`: React.ReactNode
- `selected`: boolean
- `trailing`: React.ReactNode (контент справа)

---

## 6. CSS Классы (для прямого использования)

Если не использовать компоненты React, можно применять классы CSS:

### Buttons:

```html
<!-- Filled -->
<button class="md-btn-filled">Button</button>

<!-- Outlined -->
<button class="md-btn-outlined">Button</button>

<!-- Text -->
<button class="md-btn-text">Button</button>

<!-- Tonal -->
<button class="md-btn-tonal">Button</button>

<!-- FAB -->
<button class="md-fab">+</button>

<!-- Icon Button -->
<button class="md-icon-btn">🔍</button>
```

### Cards:

```html
<div class="md-card">Card content</div>
<div class="md-card md-card-elevated">Elevated card</div>
<div class="md-card md-card-filled">Filled card</div>
<div class="md-card md-card-outlined">Outlined card</div>
```

### Chips:

```html
<div class="md-chip">Tag</div>
<div class="md-chip selected">Active</div>
<div class="md-chip outlined">Outlined chip</div>
```

### Tabs:

```html
<div class="md-tabs">
  <button class="md-tab active">Active Tab</button>
  <button class="md-tab">Other Tab</button>
</div>
```

---

## 7. Цветовые переменные Material Design 3

Используйте эти переменные в своих стилях:

```css
/* Primary colors */
background: var(--md-primary);        /* основной цвет действий */
background: var(--md-primary-container); /* контейнер первичный */
color: var(--md-on-primary);           /* текст на первичном */

/* Surface colors */
background: var(--md-surface);         /* фон панелей */
background: var(--md-surface-container); /* контейнер поверхность */
background: var(--md-surface-container-high); /* выше контейнер */
color: var(--md-on-surface);           /* текст на поверхности */
color: var(--md-on-surface-variant);   /* вторичный текст */

/* Error, Success, Warning */
color: var(--md-error);
color: var(--md-success);
color: var(--md-warning);

/* Shadows & Elevations */
box-shadow: var(--md-shadow-1);
box-shadow: var(--md-shadow-2);
box-shadow: var(--md-shadow-3);
box-shadow: var(--md-shadow-4);
box-shadow: var(--md-shadow-5);

/* Borders & Outlines */
border-color: var(--md-outline);
border-color: var(--md-outline-variant);

/* Transitions */
transition: all var(--md-transition-short);    /* 150ms */
transition: all var(--md-transition-medium);   /* 250ms */
transition: all var(--md-transition-long);     /* 350ms */

/* Border Radius (Shapes) */
border-radius: var(--md-shape-xs);    /* 0.25rem */
border-radius: var(--md-shape-sm);    /* 0.5rem */
border-radius: var(--md-shape);       /* 0.75rem */
border-radius: var(--md-shape-lg);    /* 1rem */
border-radius: var(--md-shape-full);  /* 9999px */
```

---

## 8. Примеры компонентов (Composite)

### Список с фильтром:

```tsx
import { MdChip } from '@/components/MdChip';
import { MdList, MdListItem } from '@/components/MdListItem';
import { useState } from 'react';

function FilteredList() {
  const [filter, setFilter] = useState('all');
  
  return (
    <div className="space-y-4">
      <div className="flex gap-2">
        <MdChip
          selected={filter === 'all'}
          onClick={() => setFilter('all')}
        >
          All
        </MdChip>
        <MdChip
          selected={filter === 'active'}
          onClick={() => setFilter('active')}
        >
          Active
        </MdChip>
      </div>
      
      <MdList>
        {items.map(item => (
          <MdListItem key={item.id} primary={item.name} />
        ))}
      </MdList>
    </div>
  );
}
```

### Dialog с кнопками:

```tsx
import { MdButton } from '@/components/MdButton';

function Dialog() {
  return (
    <div className="md-dialog">
      <div className="md-dialog-header">
        <h2 className="md-dialog-title">Confirm Action</h2>
      </div>
      <div className="md-dialog-content">
        Are you sure?
      </div>
      <div className="md-dialog-actions">
        <MdButton variant="text">Cancel</MdButton>
        <MdButton variant="filled">Confirm</MdButton>
      </div>
    </div>
  );
}
```

---

## 9. Миграция существующих компонентов

При переделке существующих компонентов (Sidebar, Chat, Settings и т.д.):

1. Заменяйте старые стили на Material Design классы
2. Используйте новые цветовые переменные
3. Переходите на новые компоненты React при возможности
4. Убедитесь, что используются правильные тени и elevations
5. Добавьте нужные animations для интерактивности

---

## 10. Dark Theme (уже активен)

Все переменные Material Design 3 уже настроены для темной темы. Если понадобится light theme:

```css
@media (prefers-color-scheme: light) {
  :root {
    --md-primary: #0D47A1;
    --md-surface: #FFFFFF;
    --md-on-surface: #1C1B1F;
    /* etc */
  }
}
```

---

## Файлы:

- `ui/src/material-design.css` — все стили
- `ui/src/components/MdButton.tsx` — кнопки
- `ui/src/components/MdCard.tsx` — карточки
- `ui/src/components/MdTabs.tsx` — вкладки
- `ui/src/components/MdChip.tsx` — чипсы
- `ui/src/components/MdListItem.tsx` — список

---

## Следующие шаги:

1. ✅ Добавлены Material Design 3 переменные и компоненты
2. ⏳ Переделать Sidebar под Material Design
3. ⏳ Переделать Chat компонент
4. ⏳ Переделать Dashboard
5. ⏳ Переделать Settings
6. ⏳ Переделать Inspector / ProjectPanel
7. ⏳ Добавить Material Icons (если не используете emoji)
8. ⏳ Тестирование и оптимизация

