//! Этап 3: per-exec Windows Job Object с `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
//!
//! [`kill_on_drop`] убивает только шелл — внуки под pwsh переживают. Job Object
//! привязан к корню: закрытие хендла убивает ВЕСЬ дерево средствами ОС, без
//! taskkill. Хендл держится открытым ровно столько, сколько процесс должен
//! жить: у exec — до конца ожидания (таймаут/отмена/завершение закрывают
//! дерево), у bg-задачи — до bg_stop или конца процесса-владельца.
//!
//! Образец FFI — `src-tauri/src/self_test_browser.rs` (модуль `job`); здесь тот
//! же приём, но хендл создаётся на каждый запуск, а не один на приложение.
//!
//! Не-Windows: заглушка с тем же API (дерево живёт пока шелл; `kill_tree` —
//! no-op). Членство в job наследуется дочерними процессами автоматически,
//! поэтому достаточно привязать корень.

/// Хендл job-объекта. `None` внутри — хендл закрыт (дерево уже убито).
///
/// Сырой хендл: `Send + Sync` намеренно — хендл хранится в реестре bg-задач
/// под мьютексом и переносится между потоками как значение.
#[cfg(windows)]
pub struct JobHandle(Option<*mut u8>);

#[cfg(windows)]
unsafe impl Send for JobHandle {}
#[cfg(windows)]
unsafe impl Sync for JobHandle {}

#[cfg(windows)]
const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: u32 = 9;
#[cfg(windows)]
const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
#[cfg(windows)]
const PROCESS_SET_QUOTA: u32 = 0x0100;
#[cfg(windows)]
const PROCESS_TERMINATE: u32 = 0x0001;

#[cfg(windows)]
#[repr(C)]
struct BasicLimit {
    per_process_user_time: i64,
    per_job_user_time: i64,
    limit_flags: u32,
    _pad1: u32,
    min_work_set: usize,
    max_work_set: usize,
        active_processes: u32,
        _pad2: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

#[cfg(windows)]
#[repr(C)]
struct ExtendedLimit {
    basic: BasicLimit,
    io_counters: [u64; 6],
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory: usize,
    peak_job_memory: usize,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateJobObjectW(attributes: *const (), name: *const u16) -> *mut u8;
    fn SetInformationJobObject(
        job: *mut u8,
        job_object_information_class: u32,
        job_object_information: *const (),
        job_object_information_length: u32,
    ) -> i32;
    fn AssignProcessToJobObject(job: *mut u8, process: *mut u8) -> i32;
    fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> *mut u8;
    fn CloseHandle(object: *mut u8) -> i32;
}

#[cfg(windows)]
impl JobHandle {
    /// Создать job с KILL_ON_JOB_CLOSE. `None` — создание не удалось: вызывающий
    /// продолжает без job-а (остаётся kill_on_drop/taskkill как раньше).
    pub fn create() -> Option<JobHandle> {
        unsafe {
            let j = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if j.is_null() {
                return None;
            }
            let ext = ExtendedLimit {
                basic: BasicLimit {
                    per_process_user_time: 0,
                    per_job_user_time: 0,
                    limit_flags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                    _pad1: 0,
                    min_work_set: 0,
                    max_work_set: 0,
                            active_processes: 0,
                            _pad2: 0,
                            affinity: 0,
                            priority_class: 0,
                            scheduling_class: 0,
                        },
                io_counters: [0; 6],
                process_memory_limit: 0,
                job_memory_limit: 0,
                peak_process_memory: 0,
                peak_job_memory: 0,
            };
            let ok = SetInformationJobObject(
                j,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                &ext as *const ExtendedLimit as *const (),
                std::mem::size_of::<ExtendedLimit>() as u32,
            );
            if ok == 0 {
                CloseHandle(j);
                return None;
            }
            Some(JobHandle(Some(j)))
        }
    }

    /// Привязать процесс к job-у. Ошибки молча глотаем: без привязки дерево
    /// остаётся на ответственности вызывающего (kill_on_drop/taskkill).
    pub fn assign(&self, pid: u32) {
        unsafe {
            let Some(job) = self.0 else { return };
            let h = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if h.is_null() {
                return;
            }
            AssignProcessToJobObject(job, h);
            CloseHandle(h);
        }
    }

    /// Закрыть хендл → ОС убивает всё дерево. true — хендл был открыт
    /// (дерево убито сейчас); false — уже закрыт или job-а не было.
    pub fn kill_tree(&mut self) -> bool {
        match self.0.take() {
            Some(h) => unsafe { CloseHandle(h) != 0 },
            None => false,
        }
    }

    /// Открыт ли хендл (дерево ещё держится за job-ом).
    pub fn is_open(&self) -> bool {
        self.0.is_some()
    }
}

#[cfg(windows)]
impl Drop for JobHandle {
    fn drop(&mut self) {
        self.kill_tree();
    }
}

/// Не-Windows: job-объектов нет. Заглушка сохраняет API вызывающих кодов.
#[cfg(not(windows))]
pub struct JobHandle;

#[cfg(not(windows))]
impl JobHandle {
    pub fn create() -> Option<JobHandle> {
        Some(JobHandle)
    }
    pub fn assign(&self, _pid: u32) {}
    pub fn kill_tree(&mut self) -> bool {
        false
    }
    pub fn is_open(&self) -> bool {
        false
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// Жив ли процесс — так же, как в bgjobs (tasklist по PID).
    fn pid_alive(pid: u32) -> bool {
        let Ok(out) = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .creation_flags(0x0800_0000)
            .output()
        else {
            return false;
        };
        String::from_utf8_lossy(&out.stdout).contains(&pid.to_string())
    }

    /// Ждать появления файла с PID внука (команда пишет его сразу после старта).
    fn wait_pid_file(path: &std::path::Path) -> Option<u32> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok(text) = std::fs::read_to_string(path) {
                if let Some(pid) = text.trim().parse::<u32>().ok() {
                    return Some(pid);
                }
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn job_close_kills_the_whole_tree() {
        let dir = std::env::temp_dir().join(format!("ohm_job_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pidfile = dir.join("tree_pid.txt");
        // Шелл блокируется на Wait-Process; cmd+ping живут как внуки.
        let script = format!(
            "$p = Start-Process cmd.exe -ArgumentList '/c ping -t 127.0.0.1' -PassThru -WindowStyle Hidden; Set-Content '{}' $p.Id; Wait-Process -Id $p.Id",
            pidfile.display()
        );
        // Шелл выбираем как production-код: pwsh не гарантирован (на машине
        // может быть только windows PowerShell 5.1).
        let (prog, flags) = crate::tools::pick_shell_windows(None);
        let mut child = Command::new(prog)
            .args(&flags)
            .arg(&script)
            .creation_flags(0x0800_0000)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut job = JobHandle::create().expect("job object должен создаться");
        job.assign(child.id());
        let grandchild = wait_pid_file(&pidfile).expect("внук должен записать свой PID");
        assert!(pid_alive(grandchild), "внук жив до закрытия job-а");
        assert!(job.is_open());

        // Закрытие хендла — единственное действие: ни taskkill, ни kill по PID.
        assert!(job.kill_tree(), "хендл был открыт — kill_tree обязан его закрыть");
        assert!(!job.is_open());

        // Acceptance-критерий: дерево исчезает в течение 2 с после закрытия.
        let deadline = Instant::now() + Duration::from_secs(2);
        while pid_alive(grandchild) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!pid_alive(grandchild), "внук пережил закрытие job-а");
        // Шелл тоже в job-е — ОС сняла и его.
        let _ = child.wait();
        assert!(!pid_alive(grandchild));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn create_is_idempotent_and_drop_is_safe() {
        let job = JobHandle::create().expect("job object");
        job.assign(0); // несуществующий PID — не паника
        assert!(job.is_open());
        drop(job); // Drop закрывает хендл; повторного CloseHandle нет
        // второй job создаётся независимо
        let job2 = JobHandle::create().expect("второй job");
        assert!(job2.is_open());
    }
}
