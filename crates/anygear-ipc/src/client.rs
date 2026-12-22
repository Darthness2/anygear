//! A client for the AnyGear service.

use interprocess::local_socket::tokio::{prelude::*, Stream};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::endpoint::Endpoint;
use crate::protocol::{Request, Response};

#[derive(thiserror::Error, Debug)]
pub enum ClientError {
    #[error("could not talk to the AnyGear service: {0}")]
    Io(#[from] std::io::Error),
    #[error("the AnyGear service reported an error ({code}): {message}")]
    Rpc { code: i32, message: String },
    #[error("unexpected reply from the AnyGear service: {0}")]
    Protocol(String),
}

/// One connection to the service. Calls are answered in order, one at a time.
pub struct Client {
    stream: Stream,
    /// Bytes received but not yet returned as a line.
    pending: Vec<u8>,
    next_id: u64,
}

impl Client {
    /// Connects to the service. Fails if another account on the computer holds the endpoint.
    pub async fn connect(endpoint: &Endpoint) -> std::io::Result<Client> {
        let stream = Stream::connect(endpoint.to_name()?).await?;
        crate::owner::check(&stream)?;
        Ok(Client {
            stream,
            pending: Vec::new(),
            next_id: 1,
        })
    }

    /// Calls a method and decodes its result.
    pub async fn call<T: DeserializeOwned>(
        &mut self,
        method: &str,
        params: Value,
    ) -> Result<T, ClientError> {
        let id = self.next_id;
        self.next_id += 1;
        let line = serde_json::to_string(&Request::new(id, method, params))
            .map_err(|e| ClientError::Protocol(e.to_string()))?;
        let response = self.send_raw_line(&line).await?;

        if let Some(error) = response.error {
            return Err(ClientError::Rpc {
                code: error.code,
                message: error.message,
            });
        }
        if response.id != Some(id) {
            return Err(ClientError::Protocol(format!(
                "reply id {:?} does not match request id {id}",
                response.id
            )));
        }
        // A `null` result (such as "no controls for this device") deserialises as a missing one.
        let result = response.result.unwrap_or(Value::Null);
        serde_json::from_value(result).map_err(|e| ClientError::Protocol(e.to_string()))
    }

    /// Sends one line exactly as given and returns the reply. Lets tests send malformed input.
    pub async fn send_raw_line(&mut self, line: &str) -> Result<Response, ClientError> {
        let mut writer = &self.stream;
        writer.write_all(line.as_bytes()).await?;
        writer.write_all(b"\n").await?;
        writer.flush().await?;

        let reply = self.read_line().await?;
        serde_json::from_str(reply.trim_end()).map_err(|e| ClientError::Protocol(e.to_string()))
    }

    /// Reads up to and including the next line feed.
    async fn read_line(&mut self) -> Result<String, ClientError> {
        let mut reader = &self.stream;
        let mut chunk = [0u8; 4096];
        loop {
            if let Some(end) = self.pending.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.pending.drain(..=end).collect();
                return String::from_utf8(line)
                    .map_err(|e| ClientError::Protocol(format!("reply is not UTF-8: {e}")));
            }
            let read = reader.read(&mut chunk).await?;
            if read == 0 {
                return Err(ClientError::Protocol(
                    "the service closed the connection".into(),
                ));
            }
            self.pending.extend_from_slice(&chunk[..read]);
        }
    }
}
