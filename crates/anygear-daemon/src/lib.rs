//! The AnyGear background service: the only process that touches devices.

pub mod apps;
pub mod handlers;
pub mod input;
pub mod log;
pub mod rivals;

use std::io;
use std::sync::Arc;

use anygear_ipc::{Client, Endpoint};
use interprocess::local_socket::{
    tokio::{prelude::*, Listener, Stream},
    ListenerOptions,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

pub use handlers::{handle_line, Context};

#[derive(thiserror::Error, Debug)]
pub enum ServeError {
    #[error("anygeard is already running")]
    AlreadyRunning,
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// A service that has claimed its endpoint and is ready to accept clients.
pub struct Server {
    listener: Listener,
}

/// Claims the endpoint.
///
/// Fails with [`ServeError::AlreadyRunning`] if a live service already answers there. A socket
/// file left behind by a service that is no longer running is replaced.
pub async fn bind(endpoint: &Endpoint) -> Result<Server, ServeError> {
    if Client::connect(endpoint).await.is_ok() {
        return Err(ServeError::AlreadyRunning);
    }
    let listener = ListenerOptions::new()
        .name(endpoint.to_name()?)
        .try_overwrite(true)
        .create_tokio()
        .map_err(|e| match e.kind() {
            // Another service claimed the endpoint between the check above and now.
            io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied => {
                ServeError::AlreadyRunning
            }
            _ => ServeError::Io(e),
        })?;
    Ok(Server { listener })
}

impl Server {
    /// Accepts clients until the process ends. Each client is served on its own task.
    pub async fn run(self, ctx: Arc<Context>) -> io::Result<()> {
        loop {
            let stream = match self.listener.accept().await {
                Ok(stream) => stream,
                Err(e) => {
                    log::line(&format!("could not accept a connection: {e}"));
                    continue;
                }
            };
            let ctx = Arc::clone(&ctx);
            tokio::spawn(async move {
                // A client that vanishes mid-conversation is normal; nothing to report.
                let _ = serve_client(stream, ctx).await;
            });
        }
    }
}

/// Watches which app is in front, on a thread of its own, and switches device profiles when it
/// changes. Runs until the process ends.
pub fn watch_apps(ctx: Arc<Context>) {
    std::thread::spawn(move || {
        let mut foreground = apps::Foreground::default();
        loop {
            match foreground.read() {
                Ok(app) => {
                    ctx.watching(Ok(()));
                    if let Some(app) = app {
                        for s in ctx.app_in_front(&app) {
                            if let Some(e) = &s.error {
                                log::line(&format!(
                                    "couldn't switch {} to {}: {e}",
                                    s.device, s.profile
                                ));
                            }
                        }
                    }
                }
                Err(reason) => ctx.watching(Err(reason)),
            }
            std::thread::sleep(apps::EVERY);
        }
    });
}

/// Starts watching for macro trigger keys. When that can't work here, macros say why.
pub fn watch_macro_keys(ctx: Arc<Context>) {
    let on = Arc::clone(&ctx);
    if let Err(reason) = input::listen(Arc::clone(&ctx.bound), Box::new(move |key| on.trigger(key)))
    {
        *ctx.macro_problem.lock().unwrap_or_else(|e| e.into_inner()) = Some(reason);
    }
}

/// Claims the endpoint and serves it. Returns only if the endpoint cannot be claimed.
pub async fn serve(endpoint: Endpoint, ctx: Arc<Context>) -> Result<(), ServeError> {
    let server = bind(&endpoint).await?;
    server.run(ctx).await?;
    Ok(())
}

async fn serve_client(stream: Stream, ctx: Arc<Context>) -> io::Result<()> {
    let mut writer = &stream;
    let mut lines = BufReader::new(&stream).lines();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let response = handle_line(&line, &ctx).await;
        let mut text = serde_json::to_string(&response).map_err(io::Error::other)?;
        text.push('\n');
        writer.write_all(text.as_bytes()).await?;
        writer.flush().await?;
    }
    Ok(())
}
