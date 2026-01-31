//! Telemetry and metrics collection.

use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};

/// Shared metrics instance.
pub type SharedMetrics = Arc<Metrics>;

/// Metrics collector for the application.
pub struct Metrics {
    /// Application start time
    start_time: Instant,
    /// Total HTTP requests received
    http_requests: AtomicU64,
    /// Total socket requests received
    socket_requests: AtomicU64,
    /// Total events appended
    events_appended: AtomicU64,
    /// Total commands executed
    commands_executed: AtomicU64,
    /// Total queries executed
    queries_executed: AtomicU64,
    /// Last event position snapshot for rate calculation
    last_event_position: AtomicU64,
    /// Timestamp of last rate calculation (millis since start)
    last_rate_calc_ms: AtomicU64,
    /// Cached events per second (x100 for precision without floats)
    events_per_sec_x100: AtomicU64,
    /// Cached events per minute
    events_per_min: AtomicU64,
    /// Last CPU time in microseconds (user + system)
    last_cpu_time_us: AtomicI64,
    /// Last wall clock for CPU calculation (millis since start)
    last_cpu_calc_ms: AtomicU64,
    /// Cached CPU usage percentage (x100 for precision)
    cpu_usage_x100: AtomicU64,
}

impl Metrics {
    pub fn new() -> Self {
        let metrics = Self {
            start_time: Instant::now(),
            http_requests: AtomicU64::new(0),
            socket_requests: AtomicU64::new(0),
            events_appended: AtomicU64::new(0),
            commands_executed: AtomicU64::new(0),
            queries_executed: AtomicU64::new(0),
            last_event_position: AtomicU64::new(0),
            last_rate_calc_ms: AtomicU64::new(0),
            events_per_sec_x100: AtomicU64::new(0),
            events_per_min: AtomicU64::new(0),
            last_cpu_time_us: AtomicI64::new(0),
            last_cpu_calc_ms: AtomicU64::new(0),
            cpu_usage_x100: AtomicU64::new(0),
        };

        // Initialize CPU baseline
        if let Some(cpu_us) = get_cpu_time_us() {
            metrics.last_cpu_time_us.store(cpu_us, Ordering::Relaxed);
        }

        metrics
    }

    /// Increment HTTP request counter.
    pub fn inc_http_request(&self) {
        self.http_requests.fetch_add(1, Ordering::Relaxed);
    }

    /// Increment socket request counter.
    pub fn inc_socket_request(&self) {
        self.socket_requests.fetch_add(1, Ordering::Relaxed);
    }

    /// Increment events appended counter.
    pub fn inc_events_appended(&self) {
        self.events_appended.fetch_add(1, Ordering::Relaxed);
    }

    /// Increment commands executed counter.
    pub fn inc_commands_executed(&self) {
        self.commands_executed.fetch_add(1, Ordering::Relaxed);
    }

    /// Increment queries executed counter.
    pub fn inc_queries_executed(&self) {
        self.queries_executed.fetch_add(1, Ordering::Relaxed);
    }

    /// Update event rate calculation based on current event position.
    pub fn update_event_rate(&self, current_position: u64) {
        let now_ms = self.start_time.elapsed().as_millis() as u64;
        let last_ms = self.last_rate_calc_ms.load(Ordering::Relaxed);
        let last_pos = self.last_event_position.load(Ordering::Relaxed);

        // Only update if at least 1 second has passed
        let elapsed_ms = now_ms.saturating_sub(last_ms);
        if elapsed_ms >= 1000 {
            let events_delta = current_position.saturating_sub(last_pos);
            // Calculate events per second * 100 for precision
            let rate_x100 = (events_delta * 100 * 1000) / elapsed_ms.max(1);
            // Calculate events per minute
            let rate_per_min = (events_delta * 60 * 1000) / elapsed_ms.max(1);

            self.events_per_sec_x100.store(rate_x100, Ordering::Relaxed);
            self.events_per_min.store(rate_per_min, Ordering::Relaxed);
            self.last_event_position.store(current_position, Ordering::Relaxed);
            self.last_rate_calc_ms.store(now_ms, Ordering::Relaxed);
        }
    }

    /// Update CPU usage calculation.
    pub fn update_cpu_usage(&self) {
        let now_ms = self.start_time.elapsed().as_millis() as u64;
        let last_ms = self.last_cpu_calc_ms.load(Ordering::Relaxed);

        // Only update if at least 1 second has passed
        let elapsed_ms = now_ms.saturating_sub(last_ms);
        if elapsed_ms >= 1000 {
            if let Some(cpu_us) = get_cpu_time_us() {
                let last_cpu_us = self.last_cpu_time_us.load(Ordering::Relaxed);
                let cpu_delta_us = cpu_us.saturating_sub(last_cpu_us);

                // CPU% = (cpu_time_delta / wall_time_delta) * 100
                // cpu_delta is in microseconds, elapsed is in milliseconds
                // So: (cpu_delta_us / 1000) / elapsed_ms * 100 = cpu_delta_us * 100 / (elapsed_ms * 1000)
                // We multiply by 100 again for x100 precision
                let cpu_pct_x100 = (cpu_delta_us as u64 * 100 * 100) / (elapsed_ms * 1000).max(1);

                self.cpu_usage_x100.store(cpu_pct_x100, Ordering::Relaxed);
                self.last_cpu_time_us.store(cpu_us, Ordering::Relaxed);
                self.last_cpu_calc_ms.store(now_ms, Ordering::Relaxed);
            }
        }
    }

    /// Get uptime in seconds.
    pub fn uptime_secs(&self) -> u64 {
        self.start_time.elapsed().as_secs()
    }

    /// Get a snapshot of current metrics.
    pub fn snapshot(&self, current_event_position: u64) -> MetricsSnapshot {
        // Update rate calculations
        self.update_event_rate(current_event_position);
        self.update_cpu_usage();

        MetricsSnapshot {
            uptime_secs: self.uptime_secs(),
            memory_bytes: get_memory_bytes(),
            cpu_usage_x100: self.cpu_usage_x100.load(Ordering::Relaxed),
            http_requests: self.http_requests.load(Ordering::Relaxed),
            socket_requests: self.socket_requests.load(Ordering::Relaxed),
            events_appended: self.events_appended.load(Ordering::Relaxed),
            commands_executed: self.commands_executed.load(Ordering::Relaxed),
            queries_executed: self.queries_executed.load(Ordering::Relaxed),
            events_per_sec_x100: self.events_per_sec_x100.load(Ordering::Relaxed),
            events_per_min: self.events_per_min.load(Ordering::Relaxed),
        }
    }
}

impl Default for Metrics {
    fn default() -> Self {
        Self::new()
    }
}

/// Get current process memory usage (RSS) in bytes.
fn get_memory_bytes() -> u64 {
    // Use getrusage which works on both macOS and Linux
    unsafe {
        let mut rusage: libc::rusage = std::mem::zeroed();
        if libc::getrusage(libc::RUSAGE_SELF, &mut rusage) == 0 {
            // ru_maxrss is in bytes on macOS, kilobytes on Linux
            #[cfg(target_os = "macos")]
            {
                return rusage.ru_maxrss as u64;
            }
            #[cfg(target_os = "linux")]
            {
                return rusage.ru_maxrss as u64 * 1024;
            }
        }
    }

    // Fallback: try /proc/self/status on Linux for current RSS (not max)
    #[cfg(target_os = "linux")]
    {
        if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
            for line in status.lines() {
                if line.starts_with("VmRSS:") {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if let Some(kb_str) = parts.get(1) {
                        if let Ok(kb) = kb_str.parse::<u64>() {
                            return kb * 1024;
                        }
                    }
                }
            }
        }
    }

    0
}

/// Get current CPU time (user + system) in microseconds.
fn get_cpu_time_us() -> Option<i64> {
    unsafe {
        let mut rusage: libc::rusage = std::mem::zeroed();
        if libc::getrusage(libc::RUSAGE_SELF, &mut rusage) == 0 {
            let user_us = rusage.ru_utime.tv_sec * 1_000_000 + rusage.ru_utime.tv_usec as i64;
            let sys_us = rusage.ru_stime.tv_sec * 1_000_000 + rusage.ru_stime.tv_usec as i64;
            return Some(user_us + sys_us);
        }
    }
    None
}

/// Snapshot of metrics at a point in time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricsSnapshot {
    /// Uptime in seconds
    pub uptime_secs: u64,
    /// Memory usage in bytes (RSS)
    pub memory_bytes: u64,
    /// CPU usage percentage * 100 (divide by 100 for actual percentage)
    pub cpu_usage_x100: u64,
    /// Total HTTP requests
    pub http_requests: u64,
    /// Total socket requests
    pub socket_requests: u64,
    /// Total events appended
    pub events_appended: u64,
    /// Total commands executed
    pub commands_executed: u64,
    /// Total queries executed
    pub queries_executed: u64,
    /// Events per second * 100 (divide by 100 for actual rate)
    pub events_per_sec_x100: u64,
    /// Events per minute
    pub events_per_min: u64,
}

impl MetricsSnapshot {
    /// Format uptime as human-readable string.
    pub fn uptime_display(&self) -> String {
        let secs = self.uptime_secs;
        if secs < 60 {
            format!("{}s", secs)
        } else if secs < 3600 {
            format!("{}m {}s", secs / 60, secs % 60)
        } else {
            format!("{}h {}m", secs / 3600, (secs % 3600) / 60)
        }
    }

    /// Format memory as human-readable string.
    pub fn memory_display(&self) -> String {
        let bytes = self.memory_bytes;
        if bytes == 0 {
            "N/A".to_string()
        } else if bytes < 1024 {
            format!("{} B", bytes)
        } else if bytes < 1024 * 1024 {
            format!("{:.1} KB", bytes as f64 / 1024.0)
        } else if bytes < 1024 * 1024 * 1024 {
            format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
        } else {
            format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
        }
    }

    /// Format CPU usage as human-readable string.
    pub fn cpu_display(&self) -> String {
        let pct = self.cpu_usage_x100 as f64 / 100.0;
        format!("{:.1}%", pct)
    }

    /// Get events per second as float.
    pub fn events_per_sec(&self) -> f64 {
        self.events_per_sec_x100 as f64 / 100.0
    }

    /// Get CPU usage as float percentage.
    pub fn cpu_usage(&self) -> f64 {
        self.cpu_usage_x100 as f64 / 100.0
    }
}
