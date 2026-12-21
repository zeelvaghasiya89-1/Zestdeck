use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;

/// Default duration for temporary "Everyone" discovery mode (10 minutes).
pub const EVERYONE_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Discovery visibility modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibilityMode {
    PairedOnly,
    Everyone,
}

impl VisibilityMode {
    #[must_use]
    pub const fn as_txt_value(self) -> &'static str {
        match self {
            Self::PairedOnly => "paired",
            Self::Everyone => "everyone",
        }
    }
}

/// Manages discovery visibility with automatic reversion from `Everyone` to `PairedOnly`.
#[derive(Clone)]
pub struct VisibilityController {
    mode: Arc<RwLock<VisibilityMode>>,
}

impl Default for VisibilityController {
    fn default() -> Self {
        Self::new()
    }
}

impl VisibilityController {
    #[must_use]
    pub fn new() -> Self {
        Self {
            mode: Arc::new(RwLock::new(VisibilityMode::PairedOnly)),
        }
    }

    pub async fn current(&self) -> VisibilityMode {
        *self.mode.read().await
    }

    pub async fn set_paired_only(&self) {
        *self.mode.write().await = VisibilityMode::PairedOnly;
    }

    /// Enable `Everyone` visibility and schedule automatic reversion after `duration`.
    pub async fn enable_everyone_for(&self, duration: Duration) {
        *self.mode.write().await = VisibilityMode::Everyone;
        let mode = Arc::clone(&self.mode);
        tokio::spawn(async move {
            tokio::time::sleep(duration).await;
            *mode.write().await = VisibilityMode::PairedOnly;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn everyone_mode_auto_reverts() {
        let vis = VisibilityController::new();
        assert_eq!(vis.current().await, VisibilityMode::PairedOnly);
        vis.enable_everyone_for(Duration::from_millis(50)).await;
        assert_eq!(vis.current().await, VisibilityMode::Everyone);
        tokio::time::sleep(Duration::from_millis(80)).await;
        assert_eq!(vis.current().await, VisibilityMode::PairedOnly);
    }
}
