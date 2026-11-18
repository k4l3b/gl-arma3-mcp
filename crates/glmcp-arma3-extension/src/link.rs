//! Abstraction over the channel back into the game (ExtensionCallback).

use arma_rs::Context;

/// Name used as `_name` in the SQF `ExtensionCallback` event handler.
pub const CALLBACK_NAME: &str = "glmcp";

pub trait GameLink: Send + Sync + 'static {
    /// Sends a callback to the game: `ExtensionCallback ["glmcp", function, data]`,
    /// where `data` arrives in SQF as an array of strings (read with `parseSimpleArray`).
    fn send(&self, function: &str, data: Vec<String>);
}

/// Real link: arma-rs callbacks (queued on a channel, delivered by arma-rs' callback thread).
pub struct ArmaLink(pub Context);

impl GameLink for ArmaLink {
    fn send(&self, function: &str, data: Vec<String>) {
        // The only error is a closed channel (extension shutting down): nothing to do.
        let _ = self.0.callback_data(CALLBACK_NAME, function, data);
    }
}
