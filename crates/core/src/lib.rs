use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub use crate::{
    disk::DiskManager,
    engine::{Engine, scheduler::SchedulerEvent},
    error::EngineError,
    server::InterceptedDownload,
};
use rdm_config::ConfigManager;
use tokio::sync::{Notify, broadcast};

pub mod disk;
pub mod engine;
pub mod error;
pub mod server;
pub mod task;
pub mod updater;

#[derive(Clone)]
pub struct Core {
    disk_manager: Arc<DiskManager>,
    engine: Arc<Engine>,
    config: Arc<ConfigManager>,
    intercept_tx: broadcast::Sender<InterceptedDownload>,
    scheduler_tx: broadcast::Sender<SchedulerEvent>,
    scheduler_notify: Arc<Notify>,
    scheduler_active: Arc<AtomicBool>,
    scheduler_started: Arc<AtomicBool>,
}

impl Core {
    pub fn new() -> Result<Self, EngineError> {
        let config = Arc::new(ConfigManager::new());
        let disk_manager = Arc::new(DiskManager::new());
        let engine = Arc::new(Engine::new(Arc::clone(&config), Arc::clone(&disk_manager))?);
        let (intercept_tx, _) = broadcast::channel(32);
        let (scheduler_tx, _) = broadcast::channel(32);

        Ok(Self {
            disk_manager,
            config,
            engine,
            intercept_tx,
            scheduler_tx,
            scheduler_notify: Arc::new(Notify::new()),
            scheduler_active: Arc::new(AtomicBool::new(false)),
            scheduler_started: Arc::new(AtomicBool::new(false)),
        })
    }

    #[inline]
    pub fn disk(&self) -> &Arc<DiskManager> {
        &self.disk_manager
    }

    #[inline]
    pub fn engine(&self) -> &Arc<Engine> {
        &self.engine
    }

    #[inline]
    pub fn config(&self) -> &Arc<ConfigManager> {
        &self.config
    }

    pub fn notify_intercepted(&self, item: InterceptedDownload) {
        let _ = self.intercept_tx.send(item);
    }

    pub fn subscribe_intercepted(&self) -> broadcast::Receiver<InterceptedDownload> {
        self.intercept_tx.subscribe()
    }

    pub fn start_scheduler(&self, handle: &tokio::runtime::Handle) {
        if self.scheduler_started.swap(true, Ordering::SeqCst) {
            return;
        }
        engine::scheduler::spawn_scheduler(
            handle,
            Arc::clone(&self.engine),
            self.scheduler_tx.clone(),
            Arc::clone(&self.scheduler_notify),
            Arc::clone(&self.scheduler_active),
        );
    }

    pub fn notify_scheduler_config_changed(&self) {
        self.scheduler_notify.notify_one();
    }

    pub fn is_scheduler_active(&self) -> bool {
        self.scheduler_active.load(Ordering::Relaxed)
    }

    pub fn subscribe_scheduler(&self) -> broadcast::Receiver<SchedulerEvent> {
        self.scheduler_tx.subscribe()
    }
}
