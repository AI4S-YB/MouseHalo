use std::{io, ptr::null};

use crate::activity::ACTIVE_INTERVAL_MS;

use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::Threading::{
        CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CancelWaitableTimer, CreateWaitableTimerExW,
        SYNCHRONIZATION_SYNCHRONIZE, SetWaitableTimerEx, TIMER_MODIFY_STATE,
    },
};

/// An auto-reset frame signal consumed by the application's message loop.
pub struct FrameClock {
    handle: HANDLE,
    running: bool,
    period_ms: u32,
}

impl FrameClock {
    pub fn new() -> Result<Self, String> {
        // No MANUAL_RESET flag: each completed wait consumes one signal, so
        // delayed frames coalesce instead of creating a backlog.
        let handle = unsafe {
            CreateWaitableTimerExW(
                null(),
                null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE,
            )
        };
        if handle.is_null() {
            return Err(format!(
                "无法创建高精度刷新计时器（需要 Windows 10 1803 或更新版本）：{}",
                io::Error::last_os_error()
            ));
        }
        Ok(Self {
            handle,
            running: false,
            period_ms: ACTIVE_INTERVAL_MS,
        })
    }

    /// Start or resume at the active interval. A running, already-fast timer
    /// is left alone so its next signal is not repeatedly pushed into the future.
    pub fn start(&mut self) -> Result<(), String> {
        if self.running && self.period_ms == ACTIVE_INTERVAL_MS {
            return Ok(());
        }
        self.arm(ACTIVE_INTERVAL_MS)
    }

    /// Change a running timer's interval. A paused timer stays paused, and an
    /// unchanged period makes no native call. `start` always resumes at 2 ms.
    pub fn set_period(&mut self, period_ms: u32) -> Result<(), String> {
        if period_ms == 0 || period_ms > i32::MAX as u32 {
            return Err("鼠标高亮刷新间隔超出有效范围".into());
        }
        if !self.running || self.period_ms == period_ms {
            return Ok(());
        }
        self.arm(period_ms)
    }

    fn arm(&mut self, period_ms: u32) -> Result<(), String> {
        // Negative due times are relative, in units of 100 ns. Reprogram only
        // when the activity mode changes; normal wakeups keep the timer's phase.
        let due_time = -(i64::from(period_ms) * 10_000);
        let started = unsafe {
            SetWaitableTimerEx(
                self.handle,
                &due_time,
                period_ms as i32,
                None,
                null(),
                null(),
                0,
            )
        };
        if started == 0 {
            return Err(format!(
                "无法启动鼠标高亮刷新计时器：{}",
                io::Error::last_os_error()
            ));
        }
        self.period_ms = period_ms;
        self.running = true;
        Ok(())
    }

    pub fn stop(&mut self) {
        if self.running {
            // The handle stays valid and exclusively owned until Drop.
            unsafe {
                CancelWaitableTimer(self.handle);
            }
            self.running = false;
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Borrowed handle; the caller must not close it or outlive this clock.
    pub fn handle(&self) -> HANDLE {
        self.handle
    }
}

impl Drop for FrameClock {
    fn drop(&mut self) {
        self.stop();
        unsafe {
            CloseHandle(self.handle);
        }
    }
}
