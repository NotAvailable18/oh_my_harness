//! Скилы — пакеты знаний, загружаемые по требованию (три уровня раскрытия).
//!
//! Архитектурное решение: список скилов НИКОГДА не попадает в системный промпт
//! (ни в каком виде, always-on стоимость = 0 токенов). Модель узнаёт о скилах
//! только через инструмент `list_skills`, пользователь — через `/skill`/`/skills`.
//!
//! Хранилище:
//! - `<moh_root>/skills/<name>/SKILL.md`            — глобальные (trusted)
//! - `<moh_root>/projects/<проект>/skills/<name>/SKILL.md` — проектные (untrusted)
//!
//! Конфликт имён: проектный скил перекрывает глобальный (как .git/config > ~/.gitconfig).
//! Битый SKILL.md не роняет скан — запись с `error`, невидимая агенту, видимая менеджеру.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Область скила: глобальная (доверенная) или проектная (недоверенная).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillScope {
    Global,
    Project(String),
}

impl SkillScope {
    /// Человекочитаемая метка для UI и списков.
    pub fn label(&self) -> String {
        match self {
            SkillScope::Global => "глобальный".to_string(),
            SkillScope::Project(p) => format!("проект «{p}»"),
        }
    }
}

/// Метаданные одного скила (уровень 1 раскрытия: name + description).
#[derive(Debug, Clone)]
pub struct SkillMeta {
    pub name: String,
    pub description: String,
    #[allow(dead_code)]
    pub requires_tools: Vec<String>,
    #[allow(dead_code)]
    pub requires_mcp: Vec<String>,
    pub scope: SkillScope,
    /// Путь к SKILL.md этого скила.
    pub path: PathBuf,
    /// Глобальные = trusted, проектные = untrusted (флаг для бейджа в UI).
    pub trusted: bool,
    /// Ошибка парсинга/валидации SKILL.md: запись невидима агенту, видна менеджеру.
    pub error: Option<String>,
}

impl SkillMeta {
    /// Скил виден профилю, если все `requires_tools` входят в allowlist профиля.
    /// Пустой allowlist = разрешены все инструменты (см. profiles::default_profiles).
    pub fn visible_for(&self, allowed_tools: &[String]) -> bool {
        if allowed_tools.is_empty() {
            return true;
        }
        self.requires_tools
            .iter()
            .all(|t| allowed_tools.iter().any(|a| a == t))
    }
}

/// Замечание валидатора SKILL.md (для кнопки «Валидировать» в менеджере).
#[derive(Debug, Clone)]
pub struct ValidationIssue {
    pub field: String,
    pub message: String,
}

/// Разобранный SKILL.md: frontmatter + тело.
#[derive(Debug, Clone)]
pub struct ParsedSkill {
    pub name: String,
    pub description: String,
    pub requires_tools: Vec<String>,
    pub requires_mcp: Vec<String>,
    pub body: String,
}

/// Реестр скилов: снимок файловой системы, пересканируется watcher'ом или при смене проекта.
#[derive(Debug, Default, Clone)]
pub struct SkillRegistry {
    pub moh_root: PathBuf,
    pub active_project: Option<String>,
    pub skills: Vec<SkillMeta>,
}

impl SkillRegistry {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Полный скан: глобальные скилы + скилы активного проекта.
    pub fn scan(moh_root: &Path, active_project: Option<&str>) -> SkillRegistry {
        let mut reg = SkillRegistry {
            moh_root: moh_root.to_path_buf(),
            active_project: active_project.map(String::from),
            skills: Vec::new(),
        };
        collect_into(
            &mut reg.skills,
            &moh_root.join("skills"),
            SkillScope::Global,
            true,
        );
        if let Some(p) = active_project {
            collect_into(
                &mut reg.skills,
                &moh_root.join("projects").join(p).join("skills"),
                SkillScope::Project(p.to_string()),
                false,
            );
        }
        reg.skills.sort_by(|a, b| {
            a.name
                .cmp(&b.name)
                .then(scope_rank(&a.scope).cmp(&scope_rank(&b.scope)))
        });
        reg
    }

    /// Перескан на месте (watcher, смена проекта).
    pub fn refresh(&mut self, moh_root: &Path, active_project: Option<&str>) {
        *self = SkillRegistry::scan(moh_root, active_project);
    }

    /// Все записи (включая битые и перекрытые) — для менеджера.
    pub fn all(&self) -> &[SkillMeta] {
        &self.skills
    }

    /// Разрешить скил по имени: проектный приоритетнее глобального; битые не разрешаются.
    pub fn resolve<'a>(&'a self, name: &str) -> Option<&'a SkillMeta> {
        let ok = |m: &SkillMeta| m.name == name && m.error.is_none();
        self.skills
            .iter()
            .find(|m| ok(m) && matches!(m.scope, SkillScope::Project(_)))
            .or_else(|| {
                self.skills
                    .iter()
                    .find(|m| ok(m) && m.scope == SkillScope::Global)
            })
    }

    /// Скилы, видимые агенту: без ошибок, перекрытые проектом глобальные отброшены,
    /// отфильтрованы по `requires_tools` профиля, отсортированы по имени.
    pub fn list_for_profile(&self, allowed_tools: &[String]) -> Vec<&SkillMeta> {
        let superseded = |m: &SkillMeta| {
            m.scope == SkillScope::Global
                && self.skills.iter().any(|o| {
                    o.name == m.name
                        && o.error.is_none()
                        && matches!(o.scope, SkillScope::Project(_))
                })
        };
        let mut out: Vec<&SkillMeta> = Vec::new();
        for m in &self.skills {
            if m.error.is_some() || superseded(m) || !m.visible_for(allowed_tools) {
                continue;
            }
            if !out.iter().any(|o| o.name == m.name) {
                out.push(m);
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// Тело SKILL.md (без frontmatter) разрешённого скила.
    pub fn load_body(&self, name: &str) -> Result<String, String> {
        let m = self
            .resolve(name)
            .ok_or_else(|| format!("скил «{name}» не найден или недоступен в текущем проекте"))?;
        let content = std::fs::read_to_string(&m.path)
            .map_err(|e| format!("не удалось прочитать {}: {e}", m.path.display()))?;
        match split_frontmatter(&content) {
            Some((_, body)) => Ok(body.trim().to_string()),
            None => Err(format!("{}: не разобран frontmatter", m.path.display())),
        }
    }

    /// Перекрыт ли глобальный скил проектным (метка «перекрыт проектным» в менеджере).
    pub fn is_superseded(&self, m: &SkillMeta) -> bool {
        m.scope == SkillScope::Global
            && self.skills.iter().any(|o| {
                o.name == m.name && o.error.is_none() && matches!(o.scope, SkillScope::Project(_))
            })
    }

    /// Суммарная оценка токенов тел загруженных скилов (для метрики «скилы: N, X токенов»).
    pub fn loaded_tokens(&self, loaded: &[String]) -> usize {
        loaded
            .iter()
            .filter_map(|n| self.load_body(n).ok())
            .map(|b| crate::session::estimate_tokens(&b))
            .sum()
    }
}

fn scope_rank(s: &SkillScope) -> u8 {
    match s {
        SkillScope::Global => 0,
        SkillScope::Project(_) => 1,
    }
}

fn collect_into(out: &mut Vec<SkillMeta>, dir: &Path, scope: SkillScope, trusted: bool) {
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return, // каталога скилов нет — это не ошибка
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let dirname = entry.file_name().to_string_lossy().to_string();
        let file = path.join("SKILL.md");
        let mut meta = SkillMeta {
            name: dirname.clone(),
            description: String::new(),
            requires_tools: Vec::new(),
            requires_mcp: Vec::new(),
            scope: scope.clone(),
            path: file.clone(),
            trusted,
            error: None,
        };
        match std::fs::read_to_string(&file) {
            Err(e) => meta.error = Some(format!("SKILL.md не читается: {e}")),
            Ok(content) => match parse_skill(&content) {
                Ok(doc) => {
                    if doc.name != dirname {
                        meta.error = Some(format!(
                            "имя «{}» в файле не совпадает с именем папки «{dirname}»",
                            doc.name
                        ));
                    } else {
                        meta.description = doc.description;
                        meta.requires_tools = doc.requires_tools;
                        meta.requires_mcp = doc.requires_mcp;
                    }
                }
                Err(issues) => {
                    meta.error = Some(
                        issues
                            .iter()
                            .map(|i| i.message.clone())
                            .collect::<Vec<_>>()
                            .join("; "),
                    )
                }
            },
        }
        out.push(meta);
    }
}

/// Разделить содержимое SKILL.md на frontmatter (между первыми `---`) и тело.
pub fn split_frontmatter(content: &str) -> Option<(String, String)> {
    let mut lines = content.split('\n');
    if lines.next().map(str::trim) != Some("---") {
        return None;
    }
    let mut fm = String::new();
    let mut body: Vec<&str> = Vec::new();
    let mut closed = false;
    for l in lines {
        if !closed && l.trim() == "---" {
            closed = true;
            continue;
        }
        if closed {
            body.push(l);
        } else {
            fm.push_str(l);
            fm.push('\n');
        }
    }
    if !closed {
        return None;
    }
    Some((fm, body.join("\n")))
}

/// Разобрать frontmatter: `key: value`, списки — inline `[a, b]` или строки `- item`.
fn parse_fm(fm: &str) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    let mut current: Option<String> = None;
    for raw in fm.lines() {
        let line = raw.trim_end();
        if line.trim().is_empty() {
            continue;
        }
        let trimmed = line.trim_start();
        // продолжение списка: «- item»
        if let Some(key) = &current {
            if let Some(item) = trimmed.strip_prefix("- ") {
                map.entry(key.clone())
                    .or_default()
                    .push(item.trim().trim_matches('"').to_string());
                continue;
            }
        }
        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        let key = key.trim().to_string();
        let value = value.trim();
        current = Some(key.clone());
        if value.is_empty() {
            map.entry(key).or_default();
            continue;
        }
        if let Some(inner) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
            let items: Vec<String> = inner
                .split(',')
                .map(|s| s.trim().trim_matches('"').to_string())
                .filter(|s| !s.is_empty())
                .collect();
            map.insert(key, items);
        } else {
            map.insert(key, vec![value.trim_matches('"').to_string()]);
        }
    }
    map
}

/// Разобрать SKILL.md целиком; ошибки — список замечаний валидатора.
pub fn parse_skill(content: &str) -> Result<ParsedSkill, Vec<ValidationIssue>> {
    let issues = validate(content);
    if !issues.is_empty() {
        return Err(issues);
    }
    let (fm, body) = split_frontmatter(content).expect("валидатор гарантирует frontmatter");
    let map = parse_fm(&fm);
    let pick = |key: &str| -> String {
        map.get(key)
            .and_then(|v| v.first().cloned())
            .unwrap_or_default()
    };
    Ok(ParsedSkill {
        name: pick("name"),
        description: pick("description"),
        requires_tools: map.get("requires_tools").cloned().unwrap_or_default(),
        requires_mcp: map.get("requires_mcp").cloned().unwrap_or_default(),
        body,
    })
}

/// Валидатор SKILL.md для менеджера: пустой список = файл корректен.
pub fn validate(content: &str) -> Vec<ValidationIssue> {
    let mut issues: Vec<ValidationIssue> = Vec::new();
    let issue = |field: &str, message: &str| ValidationIssue {
        field: field.to_string(),
        message: message.to_string(),
    };
    let Some((fm, body)) = split_frontmatter(content) else {
        issues.push(issue(
            "frontmatter",
            "SKILL.md должен начинаться с блока --- … --- (YAML frontmatter)",
        ));
        return issues;
    };
    let map = parse_fm(&fm);
    let name = map
        .get("name")
        .and_then(|v| v.first().cloned())
        .unwrap_or_default();
    if name.trim().is_empty() {
        issues.push(issue("name", "поле name не указано"));
    } else if !valid_name(&name) {
        issues.push(issue(
            "name",
            "поле name: допустимы только строчные латинские буквы, цифры, точка, дефис и подчёркивание",
        ));
    }
    let desc = map
        .get("description")
        .and_then(|v| v.first().cloned())
        .unwrap_or_default();
    if desc.trim().is_empty() {
        issues.push(issue(
            "description",
            "поле description не указано — оно показывается в списке скилов",
        ));
    }
    for key in ["requires_tools", "requires_mcp"] {
        if let Some(v) = map.get(key) {
            if v.iter().any(|s| s.trim().is_empty()) {
                issues.push(issue(key, "список содержит пустые элементы"));
            }
        }
    }
    if body.trim().is_empty() {
        issues.push(issue("body", "тело SKILL.md пустое — загружать нечего"));
    }
    issues
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-' || c == '_'
        })
}

/// Постфикс к конспекту сжатия: список загруженных скилов, чьи тела выкинуты из контекста.
/// `None`, если нечего перечислять (постфикс не добавляем).
pub fn build_compacted_skills_header(
    loaded: &[String],
    registry: &SkillRegistry,
) -> Option<String> {
    let mut items: Vec<String> = Vec::new();
    for n in loaded {
        if let Some(m) = registry.resolve(n) {
            items.push(format!(
                "- {}: {} [{} · {}]",
                m.name,
                m.description,
                m.scope.label(),
                if m.trusted { "trusted" } else { "untrusted" }
            ));
        }
    }
    if items.is_empty() {
        return None;
    }
    Some(format!(
        "<compacted_skills>\nПосле сжатия тела следующих загруженных скилов убраны из контекста (остались только описания):\n{}\nЕсли понадобится полное содержимое скила — вызови инструмент load_skill с именем скила.\n</compacted_skills>",
        items.join("\n")
    ))
}

/// Убрать старый блок `<compacted_skills>` из текста конспекта (перед повторным сжатием),
/// чтобы постфикс не задваивался.
pub fn strip_compacted_skills(text: &str) -> String {
    let mut out = String::new();
    let mut skip = false;
    for line in text.lines() {
        if line.contains("<compacted_skills>") {
            skip = true;
            continue;
        }
        if skip {
            if line.contains("</compacted_skills>") {
                skip = false;
            }
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

/// Ответ инструмента `list_skills`: доступные агенту скилы.
pub fn call_list(registry: &SkillRegistry, allowed_tools: &[String]) -> String {
    let list = registry.list_for_profile(allowed_tools);
    if list.is_empty() {
        return "Доступных скилов нет.".to_string();
    }
    let mut out = String::from("Доступные скилы (тело загружается инструментом load_skill):\n");
    for m in list {
        out.push_str(&format!(
            "- {}: {} [{} · {}]\n",
            m.name,
            m.description,
            m.scope.label(),
            if m.trusted { "trusted" } else { "untrusted" }
        ));
    }
    out
}

/// Ответ инструмента `load_skill`. Несовместимость с профилем — ошибка с указанием
/// нужных инструментов (не молча). При успехе имя добавляется в `loaded`.
pub fn call_load(
    registry: &SkillRegistry,
    allowed_tools: &[String],
    name: &str,
    loaded: &mut Vec<String>,
) -> String {
    let Some(m) = registry.resolve(name) else {
        return format!(
            "ERROR: скил «{name}» не найден или недоступен в текущем проекте — посмотри список через list_skills"
        );
    };
    if !m.visible_for(allowed_tools) {
        let missing: Vec<&str> = m
            .requires_tools
            .iter()
            .filter(|t| !allowed_tools.is_empty() && !allowed_tools.iter().any(|a| a == *t))
            .map(String::as_str)
            .collect();
        return format!(
            "ERROR: скил «{name}» требует инструменты: {} — они не разрешены текущим профилем",
            missing.join(", ")
        );
    }
    match registry.load_body(name) {
        Ok(body) => {
            if !loaded.iter().any(|n| n == name) {
                loaded.push(name.to_string());
            }
            format!("Скил «{name}» загружен. Содержимое SKILL.md:\n\n{body}")
        }
        Err(e) => format!("ERROR: не удалось загрузить скил «{name}»: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        // временные папки держим внутри target/: глобальный %TEMP% может быть
        // недоступен в песочнице (PermissionDenied), а target — рабочая зона сборки
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("tmp")
            .join(format!("moh_skills_{name}_{}", std::process::id()));
        std::fs::remove_dir_all(&p).ok();
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn write_skill(root: &Path, dir: &Path, content: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(root.join(dir).join("SKILL.md"), content).unwrap();
    }

    fn root_of(p: &PathBuf) -> &Path {
        p.as_path()
    }

    const GOOD: &str = "---\nname: git-workflow\ndescription: Как вести ветки и коммиты\nrequires_tools: [run_cmd]\n---\n\n# Git workflow\n1. Ветки feature/*\n2. Коммиты через Conventional Commits\n";

    #[test]
    fn скан_находит_глобальные_и_проектные_скилы() {
        let root = tmp("scan");
        write_skill(
            root_of(&root),
            &root.join("skills").join("git-workflow"),
            GOOD,
        );
        write_skill(
            root_of(&root),
            &root
                .join("projects")
                .join("proj-a")
                .join("skills")
                .join("deploy"),
            "---\nname: deploy\ndescription: Деплой проекта\n---\n\n# Deploy\nmake deploy\n",
        );
        let reg = SkillRegistry::scan(&root, Some("proj-a"));
        assert_eq!(reg.all().len(), 2);
        let g = reg.resolve("git-workflow").unwrap();
        assert!(g.trusted && g.description == "Как вести ветки и коммиты");
        assert_eq!(g.requires_tools, vec!["run_cmd".to_string()]);
        let p = reg.resolve("deploy").unwrap();
        assert!(!p.trusted);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn проектный_скил_перекрыт_глобальным_только_в_resolve() {
        let root = tmp("override");
        write_skill(root_of(&root), &root.join("skills").join("dup"), GOOD);
        write_skill(
            root_of(&root),
            &root.join("projects").join("p1").join("skills").join("dup"),
            "---\nname: dup\ndescription: версия проекта\n---\n\nтело проекта\n",
        );
        let reg = SkillRegistry::scan(&root, Some("p1"));
        assert_eq!(reg.resolve("dup").unwrap().description, "версия проекта");
        // перекрытый глобальный не виден агенту
        let list = reg.list_for_profile(&[]);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].scope, SkillScope::Project("p1".into()));
        // менеджер видит обе с меткой перекрытия
        assert_eq!(reg.all().len(), 2);
        let glob = reg
            .all()
            .iter()
            .find(|m| m.scope == SkillScope::Global)
            .unwrap();
        assert!(reg.is_superseded(glob));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn битый_скил_не_роняет_скан_и_невидим_агенту() {
        let root = tmp("broken");
        write_skill(
            root_of(&root),
            &root.join("skills").join("broken"),
            "нет фронтatterа вообще",
        );
        let reg = SkillRegistry::scan(&root, None);
        assert_eq!(reg.all().len(), 1);
        assert!(reg.all()[0].error.is_some());
        assert!(reg.resolve("broken").is_none());
        assert!(reg.list_for_profile(&[]).is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn имя_в_файле_должно_совпадать_с_папкой() {
        let root = tmp("namemismatch");
        write_skill(
            root_of(&root),
            &root.join("skills").join("folder-name"),
            GOOD, // name: git-workflow ≠ folder-name
        );
        let reg = SkillRegistry::scan(&root, None);
        assert!(reg.all()[0]
            .error
            .as_ref()
            .unwrap()
            .contains("не совпадает"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn list_for_profile_фильтрует_по_инструментам_профиля() {
        let root = tmp("profile");
        write_skill(
            root_of(&root),
            &root.join("skills").join("git-workflow"),
            GOOD,
        );
        write_skill(
            root_of(&root),
            &root.join("skills").join("plain"),
            "---\nname: plain\ndescription: без требований\n---\n\nтело\n",
        );
        let reg = SkillRegistry::scan(&root, None);
        // пустой allowlist = все инструменты разрешены
        assert_eq!(reg.list_for_profile(&[]).len(), 2);
        // профиль только с read_file: git-workflow скрыт (требует run_cmd)
        let only_read = vec!["read_file".to_string()];
        let list = reg.list_for_profile(&only_read);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "plain");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn load_body_возвращает_тело_без_frontmatter() {
        let root = tmp("body");
        write_skill(
            root_of(&root),
            &root.join("skills").join("git-workflow"),
            GOOD,
        );
        let reg = SkillRegistry::scan(&root, None);
        let body = reg.load_body("git-workflow").unwrap();
        assert!(body.starts_with("# Git workflow"));
        assert!(!body.contains("frontmatter") && !body.contains("requires_tools"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn call_load_несовместимый_профиль_ошибка_с_инструментами() {
        let root = tmp("incompat");
        write_skill(
            root_of(&root),
            &root.join("skills").join("git-workflow"),
            GOOD,
        );
        let reg = SkillRegistry::scan(&root, None);
        let mut loaded = Vec::new();
        let out = call_load(
            &reg,
            &["read_file".to_string()],
            "git-workflow",
            &mut loaded,
        );
        assert!(out.starts_with("ERROR:") && out.contains("run_cmd"));
        assert!(loaded.is_empty());
        let out = call_load(&reg, &[], "git-workflow", &mut loaded);
        assert!(
            out.starts_with("Скил «git-workflow» загружен")
                && loaded == vec!["git-workflow".to_string()]
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn compact_header_и_его_срезание() {
        let reg = SkillRegistry::empty();
        assert!(build_compacted_skills_header(&[], &reg).is_none());
        let root = tmp("header");
        write_skill(
            root_of(&root),
            &root.join("skills").join("git-workflow"),
            GOOD,
        );
        let reg = SkillRegistry::scan(&root, None);
        let head =
            build_compacted_skills_header(&["git-workflow".to_string(), "ghost".to_string()], &reg)
                .unwrap();
        assert!(head.contains("<compacted_skills>") && head.contains("git-workflow"));
        assert!(head.contains("load_skill"));
        assert!(!head.contains("ghost"));
        let with_old = format!("конспект разговора\n{head}\nхвост");
        let stripped = strip_compacted_skills(&with_old);
        assert_eq!(stripped, "конспект разговора\nхвост");
        assert!(!stripped.contains("compacted_skills"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn валидатор_находит_ошибки() {
        assert!(validate(GOOD).is_empty());
        let bad = validate("---\nname: Bad Name\ndescription: \n---\n");
        assert!(bad.iter().any(|i| i.field == "name"));
        assert!(bad.iter().any(|i| i.field == "description"));
        assert!(bad.iter().any(|i| i.field == "body"));
        assert!(!validate("без frontmatter").is_empty());
    }
}
