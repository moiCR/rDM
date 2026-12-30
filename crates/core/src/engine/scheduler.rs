use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use chrono::{Datelike, Local, Timelike};
use rdm_config::QueueCompletionAction;
use tokio::sync::{Notify, broadcast};

use crate::{engine::Engine, task::TaskStatus};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchedulerEvent {
    WindowChanged { active: bool },
    QueueCompleted(QueueCompletionAction),
}

pub fn spawn_scheduler(
    handle: &tokio::runtime::Handle,
    engine: Arc<Engine>,
    tx: broadcast::Sender<SchedulerEvent>,
    notify: Arc<Notify>,
    active_flag: Arc<AtomicBool>,
) {
    handle.spawn(async move {
        let mut was_active: Option<bool> = None;
        let mut had_active_work = false;
        let mut saved_global_limit: Option<u64> = None;

        loop {
            let cfg = engine.config().config();
            let sched = cfg.scheduler;
            let now = Local::now();
            let is_active = sched.is_active_at(
                now.weekday().num_days_from_monday() as usize,
                now.hour() as u8,
                now.minute() as u8,
            );

            if was_active != Some(is_active) {
                let prev = was_active;
                was_active = Some(is_active);
                active_flag.store(is_active, Ordering::Relaxed);

                if prev.is_some() || is_active {
                    let _ = tx.send(SchedulerEvent::WindowChanged { active: is_active });
                }

                if is_active {
                    if sched.speed_limit_bytes_per_sec > 0 {
                        if saved_global_limit.is_none() {
                            saved_global_limit = Some(cfg.max_speed_bytes_per_sec);
                        }
                        let _ = engine.set_global_speed_limit(sched.speed_limit_bytes_per_sec);
                    }
                    if prev == Some(false) {
                        let _ = engine.resume_all_tasks().await;
                    }
                } else {
                    if let Some(original) = saved_global_limit.take() {
                        let _ = engine.set_global_speed_limit(original);
                    }
                    if prev == Some(true) && sched.enabled && sched.pause_outside_window {
                        let _ = engine.pause_all_tasks().await;
                    }
                }
            }

            let tasks = engine.all_tasks().await;
            let has_work = tasks.iter().any(|task| {
                matches!(
                    task.status(),
                    TaskStatus::Downloading
                        | TaskStatus::Connecting
                        | TaskStatus::Pending
                        | TaskStatus::Processing { .. }
                        | TaskStatus::ConversionQueued
                )
            });

            if has_work && (!sched.enabled || is_active) {
                had_active_work = true;
            } else if sched.enabled
                && had_active_work
                && !has_work
                && sched.on_complete != QueueCompletionAction::None
            {
                had_active_work = false;
                let _ = tx.send(SchedulerEvent::QueueCompleted(sched.on_complete));
            } else if !sched.enabled {
                had_active_work = false;
            }

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(15)) => {}
                _ = notify.notified() => {}
            }
        }
    });
}
