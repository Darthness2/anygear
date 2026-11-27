//! The AnyGear background service: the only process that touches devices.

pub mod handlers;

use std::io;
use std::sync::Arc;

use anygear_core::Discovery;
use anygear_ipc::{Client, Endpoint};
use interprocess::local_socket::{
    tokio::{prelude::*, Listener, Stream},
    ListenerOptions,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

pub use handlers::handle_line;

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
    pub async fn run(self, discovery: Arc<dyn Discovery>) -> io::Result<()> {
        loop {
            let stream = match self.listener.accept().await {
                Ok(stream) => stream,
                Err(e) => {
                    eprintln!("anygeard: could not accept a connection: {e}");
                    continue;
                }
            };
            let discovery = Arc::clone(&discovery);
            tokio::spawn(async move {
                // A client that vanishes mid-conversation is normal; nothing to report.
                let _ = serve_client(stream, discovery).await;
            });
        }
    }
}

/// Claims the endpoint and serves it. Returns only if the endpoint cannot be claimed.
pub async fn serve(endpoint: Endpoint, discovery: Arc<dyn Discovery>) -> Result<(), ServeError> {
    let server = bind(&endpoint).await?;
    server.run(discovery).await?;
    Ok(())
}

async fn serve_client(stream: Stream, discovery: Arc<dyn Discovery>) -> io::Result<()> {
    let mut writer = &stream;
    let mut lines = BufReader::new(&stream).lines();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let response = handle_line(&line, &discovery).await;
        let mut text = serde_json::to_string(&response).map_err(io::Error::other)?;
        text.push('\n');
        writer.write_all(text.as_bytes()).await?;
        writer.flush().await?;
    }
    Ok(())
}
