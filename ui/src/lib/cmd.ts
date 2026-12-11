/** Короткая суть команды — чтобы по одной строке карточки было понятно, что она
    делает, не раскрывая её. Это описание, а не полная команда. */

const SUBS: Record<string, Record<string, string>> = {
  git: {
    commit: "git: коммит",
    add: "git: готовим к коммиту",
    push: "git: отправляем",
    pull: "git: тянем",
    fetch: "git: тянем",
    status: "git: состояние",
    log: "git: история",
    diff: "git: изменения",
    stash: "git: откладываем",
    checkout: "git: переключаем",
    switch: "git: переключаем",
    restore: "git: отменяем правки",
    init: "git: новый репозиторий",
  },
  cargo: {
    build: "сборка Rust",
    test: "тесты Rust",
    check: "проверка компиляции",
    run: "запуск Rust",
    fmt: "форматирование",
    clippy: "линтер Rust",
    clean: "чистка сборки",
    tree: "граф зависимостей",
  },
  npm: { install: "ставим пакеты", i: "ставим пакеты", run: "скрипт пакетов", test: "тесты пакетов", ls: "список пакетов" },
  pnpm: { install: "ставим пакеты", i: "ставим пакеты", run: "скрипт пакетов", test: "тесты пакетов", ls: "список пакетов" },
  yarn: { install: "ставим пакеты", run: "скрипт пакетов", test: "тесты пакетов" },
  pip: { install: "ставим пакеты", list: "список пакетов", freeze: "список пакетов" },
};

const VERBS: Record<string, string> = {
  vitest: "тесты vitest",
  tsc: "проверка типов",
  "select-string": "поиск по файлам",
  grep: "поиск по файлам",
  rg: "поиск по файлам",
  "get-childitem": "список файлов",
  dir: "список файлов",
  ls: "список файлов",
  "get-content": "чтение файла",
  cat: "чтение файла",
  type: "чтение файла",
  "set-content": "запись файла",
  "add-content": "дописываем в файл",
  "new-item": "создаём файл или папку",
  mkdir: "создаём папку",
  "remove-item": "удаляем",
  rm: "удаляем",
  del: "удаляем",
  "copy-item": "копируем",
  cp: "копируем",
  "move-item": "перемещаем",
  mv: "перемещаем",
  "rename-item": "переименовываем",
  "select-object": "срезаем вывод",
  "foreach-object": "обрабатываем построчно",
  "sort-object": "сортируем",
  "get-unique": "убираем дубликаты",
  "measure-object": "считаем",
  "write-output": "печатаем",
  echo: "печатаем",
  cd: "меняем папку",
  "set-location": "меняем папку",
  curl: "запрос к сети",
  wget: "загрузка из сети",
  python: "скрипт Python",
  node: "скрипт Node",
  tar: "распаковываем архив",
  docker: "docker",
  ping: "проверяем сеть",
};

/** снимаем обёртку pwsh -Command и внешние кавычки */
function stripShell(command: string): string {
  return command
    .replace(/^pwsh\s+(?:-Command|-c)\s+/i, "")
    .trim()
    .replace(/^["'`]|["'`]$/g, "")
    .trim();
}

/** навигация — не действие: описание должно называть смысл команды, а не cd */
const NAV = new Set(["cd", "set-location", "push-location", "popd"]);

/** первое, чем команда полезна: сообщение коммита, файл, узор */
function aboutOf(verb: string, rest: string): string {
  const quoted = (flag: string): string => {
    const m = new RegExp(`${flag}\\s+["']([^"']{1,40})`).exec(rest);
    return m ? m[1].trim() : "";
  };
  if (verb === "git") return quoted("-m");
  if (["select-string", "grep", "rg"].includes(verb)) return quoted("-Pattern");
  const file = /([\w.\-/\\]+\.[a-z0-9]{1,5})/i.exec(rest);
  return file ? file[1] : "";
}

const clean = (t: string): string => t.replace(/^["'`]|["'`]|["'`]$/g, "");

export function describeCommand(command: string): string {
  const body = stripShell(command);
  if (!body) return "PowerShell";

  // стадии через ; && | и переводы строки; первая содержательная и есть действие
  // (& — вызов PowerShell, его резать нельзя). Навигационные стадии (cd,
  // Set-Location) пропускаем: заголовок должен называть смысл, а не смену папки.
  const stages = body.split(/&&|[|\n;]/).map((s) => s.trim()).filter(Boolean);
  let sawNav = false;
  for (const stage of stages) {
    const tokens = stage.split(/\s+/).filter(Boolean);
    const head = tokens[0] === "&" ? tokens[1] ?? "" : tokens[0] ?? "";
    // вызов вида & '.\node_modules\.bin\vitest.cmd' run — значимо имя исполняемого файла
    const verb = (clean(head).split(/[\\/]/).pop() ?? "").toLowerCase().replace(/\.(cmd|exe|ps1)$/, "");
    const sub = (tokens.length > 1 ? clean(tokens[tokens[0] === "&" ? 2 : 1]) : "").toLowerCase();
    if (!verb) continue;
    if (NAV.has(verb)) {
      sawNav = true;
      continue;
    }

    const label = SUBS[verb]?.[sub] ?? VERBS[verb] ?? verb;
    if (!label) continue;

    // если программу вызывают по пути, этот путь — не объект действия, а сама программа
    const about = /[\\/]/.test(clean(head)) ? "" : aboutOf(verb, tokens.slice(1).join(" "));
    return about ? `${label} · ${about.slice(0, 40)}` : label;
  }
  return sawNav ? VERBS.cd : "PowerShell";
}
