/*
 * МАТЕРИАЛ ДИЗАЙН РЕДИЗАЙН КОМПОНЕНТОВ
 * 
 * Этот файл содержит примеры как переделать основные компоненты
 * Moh UI с использованием Material Design 3
 */

/* ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ */
/* 1. SIDEBAR РЕДИЗАЙН */
/* ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ */

/* Новая структура Sidebar:

<div class="md-sidebar">
  <!-- Header -->
  <div class="md-sidebar-header">
    <div class="md-brand">
      <img src="logo.png" alt="Moh" class="md-brand-icon" />
      <span class="md-brand-name">Moh</span>
      <span class="md-status-dot online"></span>
    </div>
  </div>

  <!-- Navigation - Main Items -->
  <nav class="md-sidebar-nav">
    <ul class="md-nav-list">
      <li>
        <button class="md-nav-item active">
          <span class="md-nav-icon">🏠</span>
          <span class="md-nav-label">Dashboard</span>
        </button>
      </li>
      <li>
        <button class="md-nav-item">
          <span class="md-nav-icon">💬</span>
          <span class="md-nav-label">Chat</span>
          <span class="md-badge" data-badge="1"></span>
        </button>
      </li>
      <li>
        <button class="md-nav-item">
          <span class="md-nav-icon">📋</span>
          <span class="md-nav-label">Projects</span>
        </button>
      </li>
      <li>
        <button class="md-nav-item">
          <span class="md-nav-icon">⚙️</span>
          <span class="md-nav-label">Settings</span>
        </button>
      </li>
    </ul>
  </nav>

  <!-- Current Project Card -->
  <div class="md-sidebar-project">
    <div class="md-project-card">
      <div class="md-project-header">
        <h3 class="md-project-name">My Project</h3>
        <button class="md-icon-btn">•••</button>
      </div>
      <p class="md-project-path">D:\Projects\My\Path</p>
      <div class="md-project-status">
        <span class="md-status-indicator online"></span>
        <span class="md-status-text">Active</span>
      </div>
    </div>
  </div>

  <!-- Footer / Help -->
  <div class="md-sidebar-footer">
    <button class="md-nav-item">
      <span class="md-nav-icon">❓</span>
      <span class="md-nav-label">Help</span>
    </button>
    <button class="md-nav-item">
      <span class="md-nav-icon">ℹ️</span>
      <span class="md-nav-label">About</span>
    </button>
  </div>
</div>

Стили для Sidebar:
*/

.md-sidebar {
  display: flex;
  flex-direction: column;
  width: var(--sidebar);
  height: 100%;
  background: var(--md-surface);
  border-right: 1px solid var(--md-outline-variant);
  overflow: hidden;
}

.md-sidebar-header {
  padding: 1.5rem 1rem;
  border-bottom: 1px solid var(--md-outline-variant);
}

.md-brand {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  cursor: pointer;
  transition: all var(--md-transition-short);
}

.md-brand:hover {
  opacity: 0.9;
}

.md-brand-icon {
  width: 2rem;
  height: 2rem;
  border-radius: 50%;
  object-fit: cover;
}

.md-brand-name {
  flex: 1;
  font-size: 1.125rem;
  font-weight: 600;
  color: var(--md-on-surface);
}

.md-status-dot {
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
  background: var(--md-success);
  flex: none;
}

.md-status-dot.offline {
  background: var(--md-warning);
}

/* Navigation List */
.md-sidebar-nav {
  flex: 1;
  overflow-y: auto;
  padding: 0.5rem 0;
}

.md-nav-list {
  list-style: none;
  padding: 0;
  margin: 0;
}

.md-nav-item {
  display: flex;
  align-items: center;
  gap: 1rem;
  
  width: 100%;
  padding: 0.75rem 1rem;
  
  background: transparent;
  color: var(--md-on-surface-variant);
  border: none;
  border-left: 3px solid transparent;
  
  font-size: 0.875rem;
  font-weight: 500;
  text-align: left;
  cursor: pointer;
  
  transition: all var(--md-transition-short);
}

.md-nav-item:hover {
  background: rgba(232, 231, 241, 0.05);
  color: var(--md-on-surface);
}

.md-nav-item.active {
  background: rgba(99, 102, 241, 0.12);
  color: var(--md-primary);
  border-left-color: var(--md-primary);
}

.md-nav-icon {
  font-size: 1.5rem;
  display: flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 24px;
}

.md-nav-label {
  flex: 1;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

/* Project Card in Sidebar */
.md-sidebar-project {
  padding: 1rem;
  border-top: 1px solid var(--md-outline-variant);
  border-bottom: 1px solid var(--md-outline-variant);
}

.md-project-card {
  background: var(--md-surface-container);
  border: 1px solid var(--md-outline-variant);
  border-radius: var(--md-shape);
  padding: 1rem;
  transition: all var(--md-transition-short);
}

.md-project-card:hover {
  background: var(--md-surface-container-high);
  box-shadow: var(--md-shadow-1);
}

.md-project-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 0.5rem;
}

.md-project-name {
  font-size: 0.95rem;
  font-weight: 600;
  color: var(--md-on-surface);
  margin: 0;
}

.md-project-path {
  font-size: 0.7rem;
  color: var(--md-on-surface-variant);
  margin: 0.25rem 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.md-project-status {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  margin-top: 0.5rem;
  font-size: 0.75rem;
  color: var(--md-on-surface-variant);
}

.md-status-indicator {
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
  background: var(--md-success);
}

.md-status-indicator.offline {
  background: var(--md-warning);
}

/* Sidebar Footer */
.md-sidebar-footer {
  padding: 0.5rem 0;
  border-top: 1px solid var(--md-outline-variant);
  display: flex;
  flex-direction: column;
}

/* ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ */
/* 2. CHAT РЕДИЗАЙН */
/* ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ */

/*
Структура Chat:

<div class="md-chat">
  <!-- Header -->
  <div class="md-chat-header">
    <div class="md-chat-title">My Project</div>
    <div class="md-chat-status">Active Session</div>
  </div>

  <!-- Messages Container -->
  <div class="md-chat-messages">
    <!-- User Message -->
    <div class="md-message user">
      <div class="md-message-avatar">👤</div>
      <div class="md-message-content">
        <div class="md-message-text">Hello, how are you?</div>
        <div class="md-message-time">10:30 AM</div>
      </div>
    </div>

    <!-- AI Message -->
    <div class="md-message ai">
      <div class="md-message-avatar">🤖</div>
      <div class="md-message-content">
        <div class="md-message-text">I'm doing great!</div>
        <div class="md-message-time">10:31 AM</div>
      </div>
    </div>
  </div>

  <!-- Input Area -->
  <div class="md-chat-input-area">
    <!-- Tools Tabs -->
    <div class="md-tabs">
      <button class="md-tab active">Message</button>
      <button class="md-tab">Tools</button>
      <button class="md-tab">Code</button>
    </div>

    <!-- Input Field -->
    <div class="md-chat-input-wrapper">
      <textarea
        class="md-chat-input"
        placeholder="Type a message..."
      ></textarea>

      <!-- Action Buttons -->
      <div class="md-chat-actions">
        <button class="md-icon-btn">📎</button> <!-- Attach -->
        <button class="md-icon-btn">😊</button> <!-- Emoji -->
        <button class="md-icon-btn">🎤</button> <!-- Voice -->
        <button class="md-btn md-btn-filled">Send</button>
      </div>
    </div>
  </div>
</div>

Стили для Chat:
*/

.md-chat {
  display: flex;
  flex-direction: column;
  height: 100%;
  background: var(--md-background);
}

.md-chat-header {
  padding: 1.5rem;
  border-bottom: 1px solid var(--md-outline-variant);
  background: var(--md-surface-container-low);
}

.md-chat-title {
  font-size: 1.25rem;
  font-weight: 600;
  color: var(--md-on-surface);
  margin-bottom: 0.25rem;
}

.md-chat-status {
  font-size: 0.75rem;
  color: var(--md-on-surface-variant);
}

.md-chat-messages {
  flex: 1;
  overflow-y: auto;
  padding: 1.5rem;
  display: flex;
  flex-direction: column;
  gap: 1rem;
}

.md-message {
  display: flex;
  gap: 1rem;
  align-items: flex-start;
  animation: fadeIn var(--md-transition-medium) ease;
}

.md-message.user {
  flex-direction: row-reverse;
}

.md-message.ai {
  flex-direction: row;
}

.md-message-avatar {
  flex: 0 0 2.5rem;
  width: 2.5rem;
  height: 2.5rem;
  border-radius: 50%;
  background: var(--md-surface-container);
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 1.5rem;
  border: 1px solid var(--md-outline-variant);
}

.md-message-content {
  flex: 1;
  max-width: 60%;
}

.md-message-text {
  background: var(--md-surface-container);
  color: var(--md-on-surface);
  padding: 1rem;
  border-radius: var(--md-shape);
  border: 1px solid var(--md-outline-variant);
  font-size: 0.875rem;
  line-height: 1.5;
}

.md-message.ai .md-message-text {
  background: var(--md-primary-container);
  color: var(--md-on-primary);
  border-color: var(--md-primary);
}

.md-message-time {
  font-size: 0.7rem;
  color: var(--md-on-surface-variant);
  margin-top: 0.25rem;
  padding: 0 1rem;
  text-align: right;
}

.md-message.user .md-message-time {
  text-align: left;
}

/* Chat Input Area */
.md-chat-input-area {
  padding: 1rem;
  border-top: 1px solid var(--md-outline-variant);
  background: var(--md-surface-container-low);
}

.md-chat-input-wrapper {
  display: flex;
  gap: 0.75rem;
  align-items: flex-end;
  margin-top: 0.75rem;
}

.md-chat-input {
  flex: 1;
  background: var(--md-surface-container);
  border: 1px solid var(--md-outline);
  border-radius: var(--md-shape-sm);
  color: var(--md-on-surface);
  padding: 0.75rem 1rem;
  font-size: 0.875rem;
  font-family: inherit;
  resize: vertical;
  min-height: 2.5rem;
  max-height: 10rem;
  transition: all var(--md-transition-short);
}

.md-chat-input:focus {
  outline: none;
  border-color: var(--md-primary);
  box-shadow: 0 0 0 2px rgba(99, 102, 241, 0.1);
}

.md-chat-actions {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}

/* ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ */
/* 3. DASHBOARD РЕДИЗАЙН */
/* ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ */

/*
Структура Dashboard:

<div class="md-dashboard">
  <h1>Dashboard</h1>

  <!-- Stats Grid -->
  <div class="md-stats-grid">
    <div class="md-stat-card">
      <div class="md-stat-label">RAM Usage</div>
      <div class="md-stat-value">46.7 / 67.8 GB</div>
      <div class="md-stat-progress">
        <div class="md-progress-bar" style="width: 68.8%"></div>
      </div>
    </div>

    <div class="md-stat-card">
      <div class="md-stat-label">VRAM Usage</div>
      <div class="md-stat-value">6.05 / 7.77 GB</div>
      <div class="md-stat-progress">
        <div class="md-progress-bar" style="width: 77.8%"></div>
      </div>
    </div>
  </div>

  <!-- Active Processes -->
  <div class="md-section">
    <h2 class="md-section-title">Active Processes (3)</h2>
    <div class="md-process-list">
      <div class="md-process-item">
        <div class="md-process-icon">🔧</div>
        <div class="md-process-info">
          <div class="md-process-name">Strata</div>
          <div class="md-process-detail">Port: 8080 • 42 ms</div>
        </div>
        <button class="md-icon-btn">•••</button>
      </div>
    </div>
  </div>

  <!-- Recent Events -->
  <div class="md-section">
    <h2 class="md-section-title">Recent Events</h2>
    <div class="md-timeline">
      <div class="md-timeline-item">
        <div class="md-timeline-time">16:32</div>
        <div class="md-timeline-dot online"></div>
        <div class="md-timeline-text">Started process: Strata</div>
      </div>
    </div>
  </div>
</div>

Стили для Dashboard:
*/

.md-dashboard {
  padding: 2rem;
  overflow-y: auto;
  height: 100%;
}

.md-dashboard h1 {
  font-size: 2rem;
  font-weight: 700;
  color: var(--md-on-surface);
  margin: 0 0 2rem 0;
}

.md-stats-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
  gap: 1.5rem;
  margin-bottom: 2rem;
}

.md-stat-card {
  background: var(--md-surface-container);
  border: 1px solid var(--md-outline-variant);
  border-radius: var(--md-shape);
  padding: 1.5rem;
  transition: all var(--md-transition-short);
}

.md-stat-card:hover {
  background: var(--md-surface-container-high);
  box-shadow: var(--md-shadow-2);
}

.md-stat-label {
  font-size: 0.75rem;
  color: var(--md-on-surface-variant);
  text-transform: uppercase;
  letter-spacing: 0.5px;
  margin-bottom: 0.5rem;
  font-weight: 500;
}

.md-stat-value {
  font-size: 1.5rem;
  font-weight: 700;
  color: var(--md-on-surface);
  margin-bottom: 1rem;
}

.md-stat-progress {
  width: 100%;
  height: 6px;
  background: var(--md-outline-variant);
  border-radius: 999px;
  overflow: hidden;
}

.md-stat-progress .md-progress-bar {
  height: 100%;
  background: var(--md-primary);
  transition: width 0.3s ease;
  border-radius: 999px;
}

.md-section {
  margin-bottom: 2rem;
}

.md-section-title {
  font-size: 1.125rem;
  font-weight: 600;
  color: var(--md-on-surface);
  margin: 0 0 1rem 0;
}

.md-process-list {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
}

.md-process-item {
  display: flex;
  align-items: center;
  gap: 1rem;
  
  background: var(--md-surface-container);
  border: 1px solid var(--md-outline-variant);
  border-radius: var(--md-shape);
  padding: 1rem;
  
  cursor: pointer;
  transition: all var(--md-transition-short);
}

.md-process-item:hover {
  background: var(--md-surface-container-high);
}

.md-process-icon {
  font-size: 1.75rem;
  flex: 0 0 2.5rem;
  display: flex;
  align-items: center;
  justify-content: center;
}

.md-process-info {
  flex: 1;
}

.md-process-name {
  font-size: 0.95rem;
  font-weight: 600;
  color: var(--md-on-surface);
}

.md-process-detail {
  font-size: 0.75rem;
  color: var(--md-on-surface-variant);
  margin-top: 0.25rem;
}

/* Timeline */
.md-timeline {
  position: relative;
  padding-left: 2rem;
}

.md-timeline-item {
  display: flex;
  align-items: center;
  gap: 1rem;
  padding: 0.75rem 0;
  position: relative;
}

.md-timeline-time {
  position: absolute;
  left: -2rem;
  font-size: 0.75rem;
  color: var(--md-on-surface-variant);
  width: 1.5rem;
  text-align: right;
}

.md-timeline-dot {
  position: absolute;
  left: -0.75rem;
  width: 1rem;
  height: 1rem;
  border-radius: 50%;
  background: var(--md-primary);
  border: 2px solid var(--md-surface);
  flex: 0 0 1rem;
}

.md-timeline-dot.online {
  background: var(--md-success);
}

.md-timeline-text {
  font-size: 0.875rem;
  color: var(--md-on-surface-variant);
}
