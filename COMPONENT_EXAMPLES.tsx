/*
 * MATERIAL DESIGN 3 — ПРИМЕРЫ ПОЛНЫХ КОМПОНЕНТОВ
 * 
 * Этот файл содержит готовые примеры полных компонентов
 * которые можно копировать и адаптировать в проект.
 */

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 1. DASHBOARD КОМПОНЕНТ
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/*
import React from 'react';
import { MdCard } from './MdCard';
import { MdButton } from './MdButton';

export function Dashboard() {
  const stats = [
    { label: 'RAM Usage', value: '46.7 / 67.8 GB', percent: 68.8 },
    { label: 'VRAM Usage', value: '6.05 / 7.77 GB', percent: 77.8 },
  ];

  const processes = [
    { 
      id: 1, 
      name: 'Strata', 
      icon: '⚙️',
      port: '8080',
      latency: '42 ms',
      session: 'Chat'
    },
    {
      id: 2,
      name: 'dsh-web',
      icon: '🌐',
      port: '3001',
      latency: '38 ms',
      session: 'UI'
    },
  ];

  const events = [
    { time: '16:32', status: 'online', text: 'Started process: Strata' },
    { time: '16:31', status: 'info', text: 'Configuration updated' },
    { time: '16:28', status: 'offline', text: 'Process: dsh-web stopped' },
  ];

  return (
    <div className="p-8 overflow-y-auto h-full bg-[var(--md-background)]">
      <h1 className="text-4xl font-bold mb-8 text-[var(--md-on-surface)]">
        Dashboard
      </h1>

      {/* Statistics Grid */}
      <div className="grid grid-cols-2 gap-6 mb-8">
        {stats.map(stat => (
          <MdCard key={stat.label} variant="outlined">
            <div className="text-xs font-semibold uppercase tracking-wide mb-2 text-[var(--md-on-surface-variant)]">
              {stat.label}
            </div>
            <div className="text-2xl font-bold mb-4 text-[var(--md-on-surface)]">
              {stat.value}
            </div>
            <div className="w-full h-1.5 bg-[var(--md-outline-variant)] rounded-full overflow-hidden">
              <div
                className="h-full bg-[var(--md-primary)] rounded-full transition-all"
                style={{ width: `${stat.percent}%` }}
              />
            </div>
          </MdCard>
        ))}
      </div>

      {/* Active Processes */}
      <div className="mb-8">
        <h2 className="text-xl font-semibold mb-4 text-[var(--md-on-surface)]">
          Active Processes
        </h2>
        <div className="space-y-3">
          {processes.map(proc => (
            <MdCard key={proc.id} variant="outlined" className="hover:shadow-md cursor-pointer">
              <div className="flex items-center gap-4">
                <div className="text-2xl">{proc.icon}</div>
                <div className="flex-1">
                  <div className="font-semibold text-[var(--md-on-surface)]">
                    {proc.name}
                  </div>
                  <div className="text-xs text-[var(--md-on-surface-variant)]">
                    Port: {proc.port} • Session: {proc.session}
                  </div>
                </div>
                <div className="text-sm font-medium text-[var(--md-success)]">
                  ~ {proc.latency}
                </div>
              </div>
            </MdCard>
          ))}
        </div>
      </div>

      {/* Recent Events */}
      <div>
        <h2 className="text-xl font-semibold mb-4 text-[var(--md-on-surface)]">
          Recent Events
        </h2>
        <div className="relative pl-8">
          {events.map((event, idx) => (
            <div key={idx} className="flex items-center gap-3 py-3">
              <div className="absolute -left-4 w-2 h-2 rounded-full bg-[var(--md-primary)]" />
              <span className="text-xs text-[var(--md-on-surface-variant)] w-12">
                {event.time}
              </span>
              <span className="text-sm text-[var(--md-on-surface)]">
                {event.text}
              </span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

export default Dashboard;
*/

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 2. SIDEBAR КОМПОНЕНТ
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/*
import React, { useState } from 'react';
import { MdCard } from './MdCard';
import { MdButton } from './MdButton';

interface SidebarProps {
  currentProject?: { id: string; name: string; path: string; active: boolean };
  onNavigate: (page: string) => void;
  currentPage: string;
}

export function Sidebar({ currentProject, onNavigate, currentPage }: SidebarProps) {
  const navItems = [
    { id: 'dashboard', icon: '🏠', label: 'Dashboard' },
    { id: 'chat', icon: '💬', label: 'Chat', badge: 1 },
    { id: 'projects', icon: '📋', label: 'Projects' },
    { id: 'models', icon: '🤖', label: 'Models' },
    { id: 'plugins', icon: '🔌', label: 'Plugins' },
    { id: 'notes', icon: '📝', label: 'Notes' },
  ];

  return (
    <div className="flex flex-col h-screen bg-[var(--md-surface)] border-r border-[var(--md-outline-variant)]">
      {/* Header */}
      <div className="p-6 border-b border-[var(--md-outline-variant)]">
        <div className="flex items-center gap-3 cursor-pointer hover:opacity-90 transition-opacity">
          <div className="w-8 h-8 rounded-full bg-gradient-to-br from-[var(--md-primary)] to-[var(--md-secondary)] flex items-center justify-center text-white font-bold">
            M
          </div>
          <span className="text-lg font-bold text-[var(--md-on-surface)]">Moh</span>
          <div className="w-2 h-2 rounded-full bg-[var(--md-success)] ml-auto" />
        </div>
      </div>

      {/* Navigation */}
      <nav className="flex-1 overflow-y-auto py-2">
        <ul className="space-y-1">
          {navItems.map(item => (
            <li key={item.id}>
              <button
                onClick={() => onNavigate(item.id)}
                className={`
                  w-full flex items-center gap-3 px-4 py-3 rounded-lg mx-2 transition-all
                  ${currentPage === item.id
                    ? 'bg-[var(--md-primary)] bg-opacity-15 text-[var(--md-primary)] border-l-4 border-[var(--md-primary)]'
                    : 'text-[var(--md-on-surface-variant)] hover:bg-[var(--md-surface-container)] hover:text-[var(--md-on-surface)]'
                  }
                `}
              >
                <span className="text-xl">{item.icon}</span>
                <span className="text-sm font-medium">{item.label}</span>
                {item.badge && (
                  <span className="ml-auto text-xs font-bold bg-[var(--md-error)] text-white px-2 py-0.5 rounded-full">
                    {item.badge}
                  </span>
                )}
              </button>
            </li>
          ))}
        </ul>
      </nav>

      {/* Current Project */}
      {currentProject && (
        <div className="p-4 border-t border-[var(--md-outline-variant)]">
          <MdCard variant="outlined" className="cursor-pointer hover:bg-[var(--md-surface-container-high)]">
            <div className="flex items-start justify-between mb-2">
              <h3 className="font-semibold text-[var(--md-on-surface)] text-sm">
                {currentProject.name}
              </h3>
              <button className="text-xs text-[var(--md-on-surface-variant)] hover:text-[var(--md-on-surface)]">
                •••
              </button>
            </div>
            <p className="text-xs text-[var(--md-on-surface-variant)] mb-2 truncate">
              {currentProject.path}
            </p>
            <div className="flex items-center gap-2 text-xs">
              <div className="w-1.5 h-1.5 rounded-full bg-[var(--md-success)]" />
              <span className="text-[var(--md-on-surface-variant)]">
                {currentProject.active ? 'Active' : 'Inactive'}
              </span>
            </div>
          </MdCard>
        </div>
      )}

      {/* Footer */}
      <div className="p-2 border-t border-[var(--md-outline-variant)] space-y-1">
        <button className="w-full flex items-center gap-3 px-4 py-2 rounded-lg text-[var(--md-on-surface-variant)] hover:bg-[var(--md-surface-container)] text-sm">
          <span>❓</span>
          <span>Help</span>
        </button>
        <button className="w-full flex items-center gap-3 px-4 py-2 rounded-lg text-[var(--md-on-surface-variant)] hover:bg-[var(--md-surface-container)] text-sm">
          <span>ℹ️</span>
          <span>About</span>
        </button>
      </div>
    </div>
  );
}

export default Sidebar;
*/

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 3. CHAT КОМПОНЕНТ
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/*
import React, { useState } from 'react';
import { MdButton } from './MdButton';
import { MdTabs, MdTab } from './MdTabs';

interface Message {
  id: string;
  role: 'user' | 'assistant';
  content: string;
  timestamp: string;
}

export function Chat() {
  const [messages, setMessages] = useState<Message[]>([
    {
      id: '1',
      role: 'user',
      content: 'Help me create a simple script for server startup',
      timestamp: '16:32',
    },
    {
      id: '2',
      role: 'assistant',
      content: 'Here\'s a Python script for server startup with auto-restart...',
      timestamp: '16:33',
    },
  ]);
  const [input, setInput] = useState('');
  const [tab, setTab] = useState('message');

  const handleSend = () => {
    if (input.trim()) {
      setMessages([
        ...messages,
        {
          id: Date.now().toString(),
          role: 'user',
          content: input,
          timestamp: new Date().toLocaleTimeString([], {
            hour: '2-digit',
            minute: '2-digit',
          }),
        },
      ]);
      setInput('');
    }
  };

  return (
    <div className="flex flex-col h-screen bg-[var(--md-background)]">
      {/* Header */}
      <div className="px-6 py-4 border-b border-[var(--md-outline-variant)] bg-[var(--md-surface-container-low)]">
        <h1 className="text-lg font-semibold text-[var(--md-on-surface)]">
          My Project
        </h1>
        <p className="text-xs text-[var(--md-on-surface-variant)] mt-1">
          Active Session • Chat
        </p>
      </div>

      {/* Messages */}
      <div className="flex-1 overflow-y-auto p-6 space-y-4">
        {messages.map(msg => (
          <div
            key={msg.id}
            className={`flex gap-4 ${msg.role === 'user' ? 'flex-row-reverse' : ''}`}
          >
            <div className="w-10 h-10 rounded-full bg-[var(--md-surface-container)] flex items-center justify-center flex-shrink-0 border border-[var(--md-outline-variant)]">
              {msg.role === 'user' ? '👤' : '🤖'}
            </div>
            <div className={`max-w-xs ${msg.role === 'user' ? 'text-right' : ''}`}>
              <div
                className={`px-4 py-3 rounded-lg text-sm leading-relaxed ${
                  msg.role === 'user'
                    ? 'bg-[var(--md-surface-container)] text-[var(--md-on-surface)]'
                    : 'bg-[var(--md-primary-container)] text-[var(--md-on-primary)]'
                }`}
              >
                {msg.content}
              </div>
              <p className="text-xs text-[var(--md-on-surface-variant)] mt-1 px-2">
                {msg.timestamp}
              </p>
            </div>
          </div>
        ))}
      </div>

      {/* Input Area */}
      <div className="border-t border-[var(--md-outline-variant)] bg-[var(--md-surface-container-low)] p-4">
        {/* Tools Tabs */}
        <div className="mb-4 border-b border-[var(--md-outline-variant)]">
          <div className="flex gap-0">
            {['Message', 'Tools', 'Code', 'Plan'].map(tool => (
              <button
                key={tool}
                onClick={() => setTab(tool.toLowerCase())}
                className={`px-4 py-2 text-xs font-medium border-b-2 transition-colors ${
                  tab === tool.toLowerCase()
                    ? 'text-[var(--md-primary)] border-[var(--md-primary)]'
                    : 'text-[var(--md-on-surface-variant)] border-transparent hover:text-[var(--md-on-surface)]'
                }`}
              >
                {tool}
              </button>
            ))}
          </div>
        </div>

        {/* Input */}
        <div className="flex gap-3 items-flex-end">
          <textarea
            value={input}
            onChange={e => setInput(e.target.value)}
            onKeyDown={e => {
              if (e.key === 'Enter' && !e.shiftKey) {
                e.preventDefault();
                handleSend();
              }
            }}
            placeholder="Type your message..."
            className="flex-1 bg-[var(--md-surface-container)] border border-[var(--md-outline)] text-[var(--md-on-surface)] px-4 py-2 rounded-lg text-sm focus:outline-none focus:border-[var(--md-primary)] focus:ring-2 focus:ring-[var(--md-primary)] focus:ring-opacity-10 resize-none max-h-32"
            rows={2}
          />
          <div className="flex gap-2">
            <button className="flex items-center justify-center w-10 h-10 rounded-lg text-[var(--md-on-surface-variant)] hover:bg-[var(--md-surface-container)] transition-colors">
              📎
            </button>
            <button className="flex items-center justify-center w-10 h-10 rounded-lg text-[var(--md-on-surface-variant)] hover:bg-[var(--md-surface-container)] transition-colors">
              😊
            </button>
            <MdButton variant="filled" onClick={handleSend}>
              Send
            </MdButton>
          </div>
        </div>

        <div className="text-xs text-[var(--md-on-surface-variant)] mt-2 text-center">
          Shift + Enter — новая строка
        </div>
      </div>
    </div>
  );
}

export default Chat;
*/

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// 4. SETTINGS КОМПОНЕНТ
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/*
import React, { useState } from 'react';
import { MdCard } from './MdCard';
import { MdButton } from './MdButton';
import { MdTabs, MdTab, MdTabPanel, useMdTabs } from './MdTabs';

export function Settings() {
  const { value: tab, setValue: setTab } = useMdTabs('general');
  const [settings, setSettings] = useState({
    language: 'ru',
    theme: 'dark',
    autoStart: true,
    notifications: true,
  });

  const handleChange = (key: string, value: any) => {
    setSettings(prev => ({ ...prev, [key]: value }));
  };

  const settingTabs = [
    { id: 'general', label: 'General', icon: '⚙️' },
    { id: 'interface', label: 'Interface', icon: '🎨' },
    { id: 'integrations', label: 'Integrations', icon: '🔗' },
    { id: 'about', label: 'About', icon: 'ℹ️' },
  ];

  return (
    <div className="h-screen flex flex-col bg-[var(--md-background)]">
      {/* Header */}
      <div className="px-6 py-4 border-b border-[var(--md-outline-variant)] bg-[var(--md-surface-container-low)]">
        <h1 className="text-lg font-semibold text-[var(--md-on-surface)]">
          ⚙️ Settings
        </h1>
      </div>

      {/* Tabs */}
      <div className="border-b border-[var(--md-outline-variant)]">
        <div className="flex gap-0 px-6">
          {settingTabs.map(t => (
            <button
              key={t.id}
              onClick={() => setTab(t.id)}
              className={`px-4 py-3 text-sm font-medium border-b-2 transition-colors ${
                tab === t.id
                  ? 'text-[var(--md-primary)] border-[var(--md-primary)]'
                  : 'text-[var(--md-on-surface-variant)] border-transparent hover:text-[var(--md-on-surface)]'
              }`}
            >
              {t.icon} {t.label}
            </button>
          ))}
        </div>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto p-6">
        {/* General Tab */}
        {tab === 'general' && (
          <div className="space-y-6 max-w-2xl">
            <MdCard variant="outlined">
              <div className="space-y-4">
                <div>
                  <label className="block text-sm font-medium text-[var(--md-on-surface)] mb-2">
                    Language
                  </label>
                  <select
                    value={settings.language}
                    onChange={e => handleChange('language', e.target.value)}
                    className="w-full px-4 py-2 rounded-lg bg-[var(--md-surface-container)] border border-[var(--md-outline)] text-[var(--md-on-surface)] text-sm focus:outline-none focus:border-[var(--md-primary)]"
                  >
                    <option value="en">English</option>
                    <option value="ru">Русский</option>
                    <option value="zh">中文</option>
                  </select>
                </div>

                <div>
                  <label className="block text-sm font-medium text-[var(--md-on-surface)] mb-2">
                    Theme
                  </label>
                  <select
                    value={settings.theme}
                    onChange={e => handleChange('theme', e.target.value)}
                    className="w-full px-4 py-2 rounded-lg bg-[var(--md-surface-container)] border border-[var(--md-outline)] text-[var(--md-on-surface)] text-sm focus:outline-none focus:border-[var(--md-primary)]"
                  >
                    <option value="dark">Dark</option>
                    <option value="light">Light</option>
                    <option value="auto">Auto</option>
                  </select>
                </div>

                <div className="pt-4">
                  <label className="flex items-center gap-3 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={settings.autoStart}
                      onChange={e => handleChange('autoStart', e.target.checked)}
                      className="w-5 h-5 rounded accent-[var(--md-primary)]"
                    />
                    <span className="text-sm text-[var(--md-on-surface)]">
                      Auto-start Moh on system boot
                    </span>
                  </label>
                </div>

                <div>
                  <label className="flex items-center gap-3 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={settings.notifications}
                      onChange={e => handleChange('notifications', e.target.checked)}
                      className="w-5 h-5 rounded accent-[var(--md-primary)]"
                    />
                    <span className="text-sm text-[var(--md-on-surface)]">
                      Enable notifications
                    </span>
                  </label>
                </div>
              </div>
            </MdCard>

            <div className="flex gap-3">
              <MdButton variant="filled">Save Changes</MdButton>
              <MdButton variant="outlined">Reset to Default</MdButton>
            </div>
          </div>
        )}

        {/* Other Tabs */}
        {tab !== 'general' && (
          <MdCard variant="outlined">
            <p className="text-[var(--md-on-surface-variant)]">
              {tab === 'interface' && 'Interface settings coming soon...'}
              {tab === 'integrations' && 'Integrations settings coming soon...'}
              {tab === 'about' && 'About Moh - version 0.4.6'}
            </p>
          </MdCard>
        )}
      </div>
    </div>
  );
}

export default Settings;
*/
