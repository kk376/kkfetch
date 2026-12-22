use std::str::FromStr;

pub mod battery;
pub mod colors;
pub mod cpu;
pub mod desktop;
pub mod disk;
pub mod display;
pub mod gpu;
pub mod installed;
pub mod kernel;
pub mod localip;
pub mod memory;
pub mod os;
pub mod packages;
pub mod plugin;
pub mod shell;
pub mod terminal;
pub mod theme;
pub mod title;
pub mod uptime;
pub mod win_util;
pub mod wm;

use crate::context::FetchContext;

/// Returns `true` when executing inside Windows Subsystem for Linux.
#[cfg(target_os = "linux")]
pub fn is_wsl() -> bool {
    static IS_WSL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *IS_WSL.get_or_init(|| {
        if std::env::var_os("WSL_DISTRO_NAME").is_some()
            || std::env::var_os("WSL_INTEROP").is_some()
        {
            return true;
        }
        if let Ok(osrelease) = std::fs::read_to_string("/proc/sys/kernel/osrelease") {
            if osrelease.contains("microsoft") || osrelease.contains("WSL") {
                return true;
            }
        }
        std::path::Path::new("/dev/dxg").exists()
    })
}

/// Returns `false` on non-Linux platforms.
#[cfg(not(target_os = "linux"))]
#[inline]
pub const fn is_wsl() -> bool {
    false
}

#[cfg(unix)]
const TRUSTED_PATHS: &[&str] = &[
    "/usr/bin",
    "/bin",
    "/usr/sbin",
    "/sbin",
    "/usr/local/bin",
    "/system/bin",
    "/opt/homebrew/bin",
    "/run/current-system/sw/bin",
];

#[cfg(unix)]
fn is_wsl_windows_mount(dir: &std::path::Path) -> bool {
    let Some(s) = dir.to_str() else {
        return false;
    };
    let Some(rest) = s.strip_prefix("/mnt/") else {
        return false;
    };
    let bytes = rest.as_bytes();
    matches!(bytes.first(), Some(b'a'..=b'z' | b'A'..=b'Z'))
        && matches!(bytes.get(1), None | Some(b'/'))
}

#[cfg(unix)]
fn should_skip_wsl_path_dir(dir: &std::path::Path, binary: &str, wsl: bool) -> bool {
    wsl && !binary.to_ascii_lowercase().ends_with(".exe") && is_wsl_windows_mount(dir)
}

#[cfg(unix)]
fn resolve_trusted_path(
    binary: &str,
    trusted_dirs: &[&std::path::Path],
) -> Option<std::path::PathBuf> {
    let bin_path = std::path::Path::new(binary);
    if bin_path.is_absolute() || binary.contains(std::path::MAIN_SEPARATOR) {
        return is_safe_executable(bin_path).then(|| bin_path.to_path_buf());
    }

    for dir in trusted_dirs {
        let candidate = dir.join(binary);
        if is_safe_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

#[cfg(unix)]
fn resolve_path_dirs<'a, I>(binary: &str, path_dirs: I, wsl: bool) -> Option<std::path::PathBuf>
where
    I: IntoIterator<Item = &'a std::path::Path>,
{
    for dir in path_dirs {
        if !dir.is_absolute()
            || should_skip_wsl_path_dir(dir, binary, wsl)
            || is_world_writable_dir(dir)
        {
            continue;
        }
        let candidate = dir.join(binary);
        if is_safe_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

#[cfg(all(unix, test))]
fn resolve_command_path_in(
    binary: &str,
    trusted_dirs: &[&std::path::Path],
    path_dirs: &[std::path::PathBuf],
    wsl: bool,
) -> Option<std::path::PathBuf> {
    if binary.is_empty() {
        return None;
    }
    resolve_trusted_path(binary, trusted_dirs).or_else(|| {
        resolve_path_dirs(
            binary,
            path_dirs.iter().map(std::path::PathBuf::as_path),
            wsl,
        )
    })
}

#[cfg(unix)]
fn resolve_command_path(binary: &str) -> Option<std::path::PathBuf> {
    if binary.is_empty() {
        return None;
    }

    let trusted: Vec<&std::path::Path> = TRUSTED_PATHS.iter().map(std::path::Path::new).collect();
    if let Some(found) = resolve_trusted_path(binary, &trusted) {
        return Some(found);
    }

    let paths = std::env::var_os("PATH")?;
    let wsl = is_wsl();
    let split: Vec<std::path::PathBuf> = std::env::split_paths(&paths).collect();
    resolve_path_dirs(binary, split.iter().map(std::path::PathBuf::as_path), wsl)
}

/// Returns a `Command` only when `binary` resolves to a safe executable,
/// skipping non-existent binary spawns and WSL `/mnt/<drive>` scans for Linux tools.
pub fn command_if_available(binary: &str) -> Option<std::process::Command> {
    #[cfg(unix)]
    {
        resolve_command_path(binary).map(std::process::Command::new)
    }
    #[cfg(not(unix))]
    {
        Some(system_command(binary))
    }
}

/// Creates a `std::process::Command` using a trusted canonical system path on Unix
/// or validated absolute `$PATH` entries (blocking `.` / relative / world-writable lookups) (F3).
pub fn system_command(binary: &str) -> std::process::Command {
    #[cfg(unix)]
    if let Some(resolved) = resolve_command_path(binary) {
        return std::process::Command::new(resolved);
    }

    std::process::Command::new(binary)
}

#[cfg(unix)]
fn is_world_writable_dir(dir: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    match std::fs::metadata(dir) {
        Ok(meta) => meta.is_dir() && (meta.permissions().mode() & 0o002 != 0),
        Err(_) => true,
    }
}

#[cfg(unix)]
fn is_safe_executable(path: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    match std::fs::metadata(path) {
        Ok(meta) => {
            let mode = meta.permissions().mode();
            meta.is_file() && (mode & 0o111 != 0) && (mode & 0o002 == 0)
        }
        Err(_) => false,
    }
}

/// Reads the parent process ID from `/proc/<pid>/status`.
#[cfg(not(windows))]
pub(crate) fn proc_ppid(pid: u32) -> Option<u32> {
    let content = std::fs::read_to_string(format!("/proc/{}/status", pid)).ok()?;
    content.lines().find_map(|line| {
        line.strip_prefix("PPid:")
            .and_then(|rest| rest.trim().parse::<u32>().ok())
    })
}

/// Reads the process name from `/proc/<pid>/comm`.
#[cfg(not(windows))]
pub(crate) fn proc_comm(pid: u32) -> Option<String> {
    let comm = std::fs::read_to_string(format!("/proc/{}/comm", pid)).ok()?;
    let trimmed = comm.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Resolves the process binary/command name via `/proc/<pid>/exe` falling back to `/proc/<pid>/comm`.
#[cfg(not(windows))]
pub(crate) fn proc_name_or_exe(pid: u32) -> Option<String> {
    if let Ok(target) = std::fs::read_link(format!("/proc/{}/exe", pid)) {
        if let Some(file_name) = target.file_name() {
            return Some(file_name.to_string_lossy().into_owned());
        }
    }
    proc_comm(pid)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleId {
    Title,
    Os,
    Host,
    Kernel,
    Installed,
    Uptime,
    Packages,
    Shell,
    Display,
    Desktop,
    Wm,
    WmTheme,
    Terminal,
    TerminalFont,
    Cpu,
    Gpu,
    Memory,
    Swap,
    Disk,
    Battery,
    LocalIp,
    Theme,
    Icons,
    Font,
    Cursor,
    Plugin,
    Colors,
}

impl ModuleId {
    pub fn all() -> &'static [ModuleId] {
        &[
            // Tier 1: Host Identity & Separator
            ModuleId::Title,
            // Tier 2: OS & Core System
            ModuleId::Os,
            ModuleId::Host,
            ModuleId::Kernel,
            ModuleId::Installed,
            ModuleId::Uptime,
            ModuleId::Packages,
            // Tier 3: Session, Desktop & UI Appearance
            ModuleId::Shell,
            ModuleId::Display,
            ModuleId::Wm,
            ModuleId::WmTheme,
            ModuleId::Desktop,
            ModuleId::Terminal,
            ModuleId::TerminalFont,
            ModuleId::Theme,
            ModuleId::Icons,
            ModuleId::Font,
            ModuleId::Cursor,
            // Tier 4: Hardware & Storage
            ModuleId::Cpu,
            ModuleId::Gpu,
            ModuleId::Memory,
            ModuleId::Swap,
            ModuleId::Disk,
            // Tier 5: Session Runtime & Extras
            ModuleId::Battery,
            ModuleId::LocalIp,
            ModuleId::Plugin,
            ModuleId::Colors,
        ]
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ModuleId::Title => "title",
            ModuleId::Os => "os",
            ModuleId::Host => "host",
            ModuleId::Kernel => "kernel",
            ModuleId::Installed => "installed",
            ModuleId::Uptime => "uptime",
            ModuleId::Packages => "packages",
            ModuleId::Shell => "shell",
            ModuleId::Display => "display",
            ModuleId::Desktop => "desktop",
            ModuleId::Wm => "wm",
            ModuleId::WmTheme => "wmtheme",
            ModuleId::Terminal => "terminal",
            ModuleId::TerminalFont => "terminalfont",
            ModuleId::Cpu => "cpu",
            ModuleId::Gpu => "gpu",
            ModuleId::Memory => "memory",
            ModuleId::Swap => "swap",
            ModuleId::Disk => "disk",
            ModuleId::Battery => "battery",
            ModuleId::LocalIp => "localip",
            ModuleId::Theme => "theme",
            ModuleId::Icons => "icons",
            ModuleId::Font => "font",
            ModuleId::Cursor => "cursor",
            ModuleId::Plugin => "plugin",
            ModuleId::Colors => "colors",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<ModuleId> {
        s.parse::<ModuleId>().ok()
    }
}

impl FromStr for ModuleId {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_lowercase().as_str() {
            "title" => Ok(ModuleId::Title),
            "os" => Ok(ModuleId::Os),
            "host" => Ok(ModuleId::Host),
            "kernel" => Ok(ModuleId::Kernel),
            "installed" | "install" | "installdate" | "osinstall" => Ok(ModuleId::Installed),
            "uptime" => Ok(ModuleId::Uptime),
            "packages" | "pkgs" => Ok(ModuleId::Packages),
            "shell" => Ok(ModuleId::Shell),
            "display" | "resolution" | "screen" => Ok(ModuleId::Display),
            "desktop" | "de" => Ok(ModuleId::Desktop),
            "wm" | "windowmanager" => Ok(ModuleId::Wm),
            "wmtheme" | "wm_theme" => Ok(ModuleId::WmTheme),
            "terminal" | "term" => Ok(ModuleId::Terminal),
            "terminalfont" | "terminal_font" | "termfont" | "term_font" => {
                Ok(ModuleId::TerminalFont)
            }
            "cpu" => Ok(ModuleId::Cpu),
            "gpu" => Ok(ModuleId::Gpu),
            "memory" | "mem" => Ok(ModuleId::Memory),
            "swap" => Ok(ModuleId::Swap),
            "disk" => Ok(ModuleId::Disk),
            "battery" | "bat" => Ok(ModuleId::Battery),
            "localip" | "local_ip" | "ip" => Ok(ModuleId::LocalIp),
            "theme" | "gtk" | "gtktheme" => Ok(ModuleId::Theme),
            "icons" | "icontheme" => Ok(ModuleId::Icons),
            "font" | "fonts" | "gtkfont" => Ok(ModuleId::Font),
            "cursor" | "cursortheme" | "mouse" => Ok(ModuleId::Cursor),
            "plugin" | "plugins" | "custom" => Ok(ModuleId::Plugin),
            "colors" | "palette" => Ok(ModuleId::Colors),
            _ => Err(()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ModuleOutput {
    pub id: ModuleId,
    pub label: String,
    pub value: String,
    pub custom_rendered: Option<String>,
}

/// System metric collector trait. Supports both single-output and multi-output collectors (e.g. multi-GPU, multi-disk).
pub trait Collector: Send + Sync {
    fn id(&self) -> ModuleId;
    fn collect(&self, ctx: &FetchContext) -> Option<ModuleOutput> {
        self.collect_multiple(ctx).into_iter().next()
    }
    fn collect_multiple(&self, ctx: &FetchContext) -> Vec<ModuleOutput> {
        self.collect(ctx).into_iter().collect()
    }
}

pub struct ModuleRegistry {
    collectors: Vec<Box<dyn Collector>>,
}

#[cfg(not(windows))]
fn is_fast_module(id: ModuleId) -> bool {
    matches!(
        id,
        ModuleId::Title
            | ModuleId::Os
            | ModuleId::Host
            | ModuleId::Kernel
            | ModuleId::Installed
            | ModuleId::Uptime
            | ModuleId::Desktop
            | ModuleId::Wm
            | ModuleId::WmTheme
            | ModuleId::Terminal
            | ModuleId::TerminalFont
            | ModuleId::Cpu
            | ModuleId::Memory
            | ModuleId::Swap
            | ModuleId::Shell
            | ModuleId::LocalIp
            | ModuleId::Theme
            | ModuleId::Icons
            | ModuleId::Font
            | ModuleId::Cursor
            | ModuleId::Plugin
            | ModuleId::Colors
    )
}

#[cfg(windows)]
fn is_fast_module(id: ModuleId) -> bool {
    !matches!(id, ModuleId::Packages | ModuleId::LocalIp)
}

impl ModuleRegistry {
    pub fn new() -> Self {
        let collectors: Vec<Box<dyn Collector>> = vec![
            Box::new(title::TitleCollector),
            Box::new(os::OsCollector),
            Box::new(os::HostCollector),
            Box::new(kernel::KernelCollector),
            Box::new(installed::InstalledCollector),
            Box::new(uptime::UptimeCollector),
            Box::new(packages::PackagesCollector),
            Box::new(shell::ShellCollector),
            Box::new(display::DisplayCollector),
            Box::new(wm::WmCollector),
            Box::new(wm::WmThemeCollector),
            Box::new(desktop::DesktopCollector),
            Box::new(terminal::TerminalCollector),
            Box::new(terminal::TerminalFontCollector),
            Box::new(theme::ThemeCollector),
            Box::new(theme::IconsCollector),
            Box::new(theme::FontCollector),
            Box::new(theme::CursorCollector),
            Box::new(cpu::CpuCollector),
            Box::new(gpu::GpuCollector),
            Box::new(memory::MemoryCollector),
            Box::new(memory::SwapCollector),
            Box::new(disk::DiskCollector),
            Box::new(battery::BatteryCollector),
            Box::new(localip::LocalIpCollector),
            Box::new(plugin::PluginCollector),
            Box::new(colors::ColorsCollector),
        ];

        Self { collectors }
    }

    /// Collects metrics from active modules concurrently using std::thread::scope while preserving deterministic ordering.
    pub fn collect_all(&self, ctx: &FetchContext) -> Vec<ModuleOutput> {
        self.collect_all_timed(ctx).0
    }

    /// Collects metrics from active modules concurrently while recording microsecond execution duration per module.
    /// Fast in-memory modules are evaluated directly on the calling thread to eliminate thread creation overhead.
    pub fn collect_all_timed(
        &self,
        ctx: &FetchContext,
    ) -> (Vec<ModuleOutput>, Vec<(ModuleId, std::time::Duration)>) {
        let active = &ctx.active_modules;
        if active.is_empty() {
            return (Vec::new(), Vec::new());
        }

        let results: Vec<(Vec<ModuleOutput>, ModuleId, std::time::Duration)> =
            std::thread::scope(|s| {
                enum Task<'scope> {
                    Direct(Vec<ModuleOutput>, ModuleId, std::time::Duration),
                    Spawned(
                        ModuleId,
                        std::thread::ScopedJoinHandle<
                            'scope,
                            (Vec<ModuleOutput>, ModuleId, std::time::Duration),
                        >,
                    ),
                }

                let mut tasks: Vec<Option<Task<'_>>> = (0..active.len()).map(|_| None).collect();
                let mut fast_indices = Vec::with_capacity(active.len());

                // Pass 1: spawn slow/concurrent collectors first so background work (e.g. Packages, LocalIp)
                // starts immediately before fast calling-thread collectors execute.
                for (idx, &module_id) in active.iter().enumerate() {
                    if let Some(collector) = self.collectors.iter().find(|c| c.id() == module_id) {
                        if is_fast_module(module_id) {
                            fast_indices.push((idx, module_id, collector));
                        } else {
                            let handle = s.spawn(move || {
                                let start = std::time::Instant::now();
                                let outputs = collector.collect_multiple(ctx);
                                let elapsed = start.elapsed();
                                (outputs, module_id, elapsed)
                            });
                            tasks[idx] = Some(Task::Spawned(module_id, handle));
                        }
                    }
                }

                // Pass 2: run fast in-memory / local Win32/proc collectors while spawned workers run.
                for (idx, module_id, collector) in fast_indices {
                    let start = std::time::Instant::now();
                    let outputs = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        collector.collect_multiple(ctx)
                    }))
                    .unwrap_or_default();
                    let elapsed = start.elapsed();
                    tasks[idx] = Some(Task::Direct(outputs, module_id, elapsed));
                }

                tasks
                    .into_iter()
                    .flatten()
                    .map(|task| match task {
                        Task::Direct(outs, mod_id, dur) => (outs, mod_id, dur),
                        Task::Spawned(mod_id, h) => h
                            .join()
                            .unwrap_or_else(|_| (Vec::new(), mod_id, std::time::Duration::ZERO)),
                    })
                    .collect()
            });

        let mut all_outputs = Vec::new();
        let mut timings = Vec::with_capacity(results.len());

        for (outs, mod_id, dur) in results {
            all_outputs.extend(outs);
            timings.push((mod_id, dur));
        }

        (all_outputs, timings)
    }
}

impl Default for ModuleRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Cli;

    #[test]
    fn test_module_id_from_str() {
        assert_eq!(ModuleId::from_str("os"), Some(ModuleId::Os));
        assert_eq!(ModuleId::from_str("installed"), Some(ModuleId::Installed));
        assert_eq!(ModuleId::from_str("mem"), Some(ModuleId::Memory));
        assert_eq!(ModuleId::from_str("pkgs"), Some(ModuleId::Packages));
        assert_eq!(ModuleId::from_str("theme"), Some(ModuleId::Theme));
        assert_eq!(ModuleId::from_str("icons"), Some(ModuleId::Icons));
        assert_eq!(ModuleId::from_str("font"), Some(ModuleId::Font));
        assert_eq!(ModuleId::from_str("wmtheme"), Some(ModuleId::WmTheme));
        assert_eq!(
            ModuleId::from_str("terminalfont"),
            Some(ModuleId::TerminalFont)
        );
        assert_eq!(ModuleId::from_str("cursor"), Some(ModuleId::Cursor));
        assert_eq!(ModuleId::from_str("plugin"), Some(ModuleId::Plugin));
        assert_eq!(ModuleId::from_str("palette"), Some(ModuleId::Colors));
        assert_eq!(ModuleId::from_str("invalid_mod"), None);
    }

    #[test]
    fn test_module_id_all_count() {
        assert_eq!(ModuleId::all().len(), 27);
    }

    struct PanickingCollector;
    impl Collector for PanickingCollector {
        fn id(&self) -> ModuleId {
            ModuleId::Disk
        }
        fn collect(&self, _ctx: &FetchContext) -> Option<ModuleOutput> {
            panic!("intentional panic for test");
        }
    }

    #[test]
    fn test_collect_all_timed_handles_panic() {
        let registry = ModuleRegistry {
            collectors: vec![Box::new(PanickingCollector)],
        };
        let cli = Cli {
            modules: Some(vec!["disk".to_string()]),
            ..Default::default()
        };
        let ctx = FetchContext::new(&cli);
        let prev_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let (outputs, timings) = registry.collect_all_timed(&ctx);
        std::panic::set_hook(prev_hook);
        assert!(outputs.is_empty());
        assert_eq!(timings.len(), 1);
        assert_eq!(timings[0].0, ModuleId::Disk);
    }

    #[test]
    fn test_collect_all_timed_preserves_active_module_order() {
        let registry = ModuleRegistry::new();
        let cli = Cli {
            modules: Some(vec![
                "title".to_string(),
                "packages".to_string(),
                "os".to_string(),
                "localip".to_string(),
                "uptime".to_string(),
            ]),
            ..Default::default()
        };
        let ctx = FetchContext::new(&cli);
        let (_outputs, timings) = registry.collect_all_timed(&ctx);
        let ids: Vec<ModuleId> = timings.into_iter().map(|(id, _)| id).collect();
        assert_eq!(
            ids,
            vec![
                ModuleId::Title,
                ModuleId::Packages,
                ModuleId::Os,
                ModuleId::LocalIp,
                ModuleId::Uptime,
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn test_wsl_windows_mount_path_detection() {
        use std::path::Path;

        assert!(is_wsl_windows_mount(Path::new("/mnt/c")));
        assert!(is_wsl_windows_mount(Path::new("/mnt/c/WINDOWS/system32")));
        assert!(is_wsl_windows_mount(Path::new("/mnt/D/Apps")));
        assert!(!is_wsl_windows_mount(Path::new("/mnt/wsl")));
        assert!(!is_wsl_windows_mount(Path::new("/mnt/wslg")));
        assert!(!is_wsl_windows_mount(Path::new("/mnt/backup/bin")));
        assert!(!is_wsl_windows_mount(Path::new("/usr/bin")));
        assert!(!is_wsl_windows_mount(Path::new("/mnt")));

        assert!(should_skip_wsl_path_dir(
            Path::new("/mnt/c/WINDOWS/system32"),
            "xrandr",
            true
        ));
        assert!(!should_skip_wsl_path_dir(
            Path::new("/mnt/c/WINDOWS/system32"),
            "wsl.exe",
            true
        ));
        assert!(!should_skip_wsl_path_dir(
            Path::new("/mnt/c/WINDOWS/system32"),
            "WSL.EXE",
            true
        ));
        assert!(!should_skip_wsl_path_dir(
            Path::new("/mnt/c/WINDOWS/system32"),
            "xrandr",
            false
        ));
        assert!(!should_skip_wsl_path_dir(
            Path::new("/usr/bin"),
            "xrandr",
            true
        ));
    }

    #[cfg(unix)]
    #[test]
    fn test_resolve_command_path_and_command_if_available() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let trusted = tmp.path().join("trusted");
        let path_dir = tmp.path().join("custom");
        std::fs::create_dir_all(&trusted).unwrap();
        std::fs::create_dir_all(&path_dir).unwrap();

        let bin = path_dir.join("kk_test_bin");
        std::fs::write(&bin, b"#!/bin/sh\n").unwrap();
        let mut perms = std::fs::metadata(&bin).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&bin, perms).unwrap();

        let trusted_dirs = [trusted.as_path()];
        let path_dirs = [path_dir.clone()];

        assert_eq!(
            resolve_command_path_in("kk_test_bin", &trusted_dirs, &path_dirs, true),
            Some(bin)
        );
        assert_eq!(
            resolve_command_path_in("kk_missing_xyz", &trusted_dirs, &path_dirs, true),
            None
        );
        assert!(command_if_available("kkfetch_definitely_missing_binary_999").is_none());
    }
}
