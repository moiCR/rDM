use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum QueueCompletionAction {
    #[default]
    None,
    Notify,
    QuitApp,
    Sleep,
    Shutdown,
}

fn default_stop_hour() -> u8 {
    6
}

fn default_days() -> [bool; 7] {
    [true; 7]
}

fn default_pause_outside() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SchedulerConfig {
    pub enabled: bool,
    pub start_hour: u8,
    pub start_minute: u8,
    #[serde(default = "default_stop_hour")]
    pub stop_hour: u8,
    pub stop_minute: u8,
    #[serde(default = "default_days")]
    pub days: [bool; 7],
    #[serde(default = "default_pause_outside")]
    pub pause_outside_window: bool,
    pub speed_limit_bytes_per_sec: u64,
    pub on_complete: QueueCompletionAction,
}

impl Default for SchedulerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            start_hour: 0,
            start_minute: 0,
            stop_hour: default_stop_hour(),
            stop_minute: 0,
            days: default_days(),
            pause_outside_window: default_pause_outside(),
            speed_limit_bytes_per_sec: 0,
            on_complete: QueueCompletionAction::None,
        }
    }
}

impl SchedulerConfig {
    pub fn is_active_at(&self, weekday_mon0: usize, hour: u8, minute: u8) -> bool {
        if !self.enabled {
            return false;
        }
        let start = u16::from(self.start_hour.min(23)) * 60 + u16::from(self.start_minute.min(59));
        let stop = u16::from(self.stop_hour.min(23)) * 60 + u16::from(self.stop_minute.min(59));
        let now = u16::from(hour.min(23)) * 60 + u16::from(minute.min(59));
        let day = weekday_mon0 % 7;
        let prev_day = (day + 6) % 7;

        if start == stop {
            self.days[day]
        } else if start < stop {
            self.days[day] && now >= start && now < stop
        } else {
            (self.days[day] && now >= start) || (self.days[prev_day] && now < stop)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_same_day_and_overnight_windows() {
        let same_day = SchedulerConfig {
            enabled: true,
            start_hour: 9,
            start_minute: 30,
            stop_hour: 17,
            stop_minute: 0,
            days: [true, false, false, false, false, false, false],
            ..SchedulerConfig::default()
        };
        assert!(!same_day.is_active_at(0, 9, 29));
        assert!(same_day.is_active_at(0, 9, 30));
        assert!(same_day.is_active_at(0, 16, 59));
        assert!(!same_day.is_active_at(0, 17, 0));
        assert!(!same_day.is_active_at(1, 12, 0));

        let overnight = SchedulerConfig {
            enabled: true,
            start_hour: 23,
            start_minute: 0,
            stop_hour: 6,
            stop_minute: 0,
            days: [false, false, false, false, true, false, false],
            ..SchedulerConfig::default()
        };
        assert!(overnight.is_active_at(4, 23, 30));
        assert!(overnight.is_active_at(5, 3, 0));
        assert!(!overnight.is_active_at(5, 6, 0));
        assert!(!overnight.is_active_at(5, 23, 30));
    }

    #[test]
    fn disabled_or_all_day_and_legacy_json() -> Result<(), serde_json::Error> {
        let mut cfg = SchedulerConfig {
            start_hour: 12,
            stop_hour: 12,
            days: [false, true, false, false, false, false, false],
            ..SchedulerConfig::default()
        };
        assert!(!cfg.is_active_at(1, 15, 0));
        cfg.enabled = true;
        assert!(cfg.is_active_at(1, 15, 0));
        assert!(!cfg.is_active_at(0, 15, 0));

        let legacy: SchedulerConfig = serde_json::from_str("{}")?;
        assert!(!legacy.enabled);
        assert!(legacy.pause_outside_window);
        assert_eq!(legacy.on_complete, QueueCompletionAction::None);
        Ok(())
    }
}
