//! Generic ABCI server
#[cfg(feature = "tcp")]
use std::net::ToSocketAddrs;
use std::{fmt::Debug, sync::Arc};
#[cfg(feature = "unix")]
use std::{fs, path::Path};

#[cfg(feature = "tcp")]
use tokio::net::TcpListener;
#[cfg(feature = "unix")]
use tokio::net::UnixListener;
use tokio::sync::Mutex;
use tokio_util::net::Listener;
use tracing::info;

use super::{Server, ServerRuntime, codec::Codec};
use crate::{
    CancellationToken, Error, RequestDispatcher,
    application::method_name,
    proto::abci::{Request, request::Value},
};

/// A TCP-based server for serving a specific ABCI application.
///
/// Only one incoming connection is handled at a time.
pub(super) struct GenericServer<App: RequestDispatcher, L: Listener> {
    app: App,
    listener: Arc<Mutex<L>>,
    cancel: CancellationToken,
    runtime: ServerRuntime,
    max_message_size: usize,
}

impl<App: RequestDispatcher, L: Listener> GenericServer<App, L> {
    fn new(
        app: App,
        listener: L,
        cancel: CancellationToken,
        runtime: ServerRuntime,
        max_message_size: usize,
    ) -> Self {
        Self {
            app,
            listener: Arc::new(Mutex::new(listener)),
            cancel,
            runtime,
            max_message_size,
        }
    }
}

#[cfg(feature = "tcp")]
impl<App: RequestDispatcher> GenericServer<App, TcpListener> {
    pub(super) fn bind<Addr>(
        app: App,
        addr: Addr,
        cancel: CancellationToken,
        runtime: ServerRuntime,
        max_message_size: usize,
    ) -> Result<Self, Error>
    where
        Addr: ToSocketAddrs,
    {
        let std_listener = std::net::TcpListener::bind(addr)?;
        std_listener.set_nonblocking(true)?;
        let listener = TcpListener::from_std(std_listener)?;

        // let listener = TcpListener::bind(addr).await?;
        let local_addr = listener.local_addr()?;
        info!(
            "ABCI TCP server  {} with proto {} running at {}",
            env!("CARGO_PKG_VERSION"),
            tenderdash_proto::ABCI_VERSION,
            local_addr
        );

        let server = Self::new(app, listener, cancel, runtime, max_message_size);
        Ok(server)
    }
}

#[cfg(feature = "unix")]
impl<App: RequestDispatcher> GenericServer<App, UnixListener> {
    pub(super) fn bind<Addr>(
        app: App,
        addr: Addr,
        cancel: CancellationToken,
        runtime: ServerRuntime,
        max_message_size: usize,
    ) -> Result<Self, Error>
    where
        Addr: AsRef<Path>,
    {
        let socket_file = addr.as_ref();
        fs::remove_file(socket_file).ok();

        let listener = UnixListener::bind(addr)?;

        // let listener = TcpListener::bind(addr).await?;
        let local_addr = listener.local_addr()?;
        info!(
            "ABCI Unix server {} with proto {} running at {:?}",
            env!("CARGO_PKG_VERSION"),
            tenderdash_proto::ABCI_VERSION,
            local_addr
        );

        let server = Self::new(app, listener, cancel, runtime, max_message_size);
        Ok(server)
    }
}

impl<App: RequestDispatcher, L: Listener> Server for GenericServer<App, L>
where
    L: Listener + Send + Sync + 'static,
    L::Addr: Send + Debug,
    L::Io: Send,
{
    fn next_client(&self) -> Result<(), Error> {
        // we create child token to stop the codec but not kill the app
        let cancel_token = self.cancel.child_token();
        let listener = Arc::clone(&self.listener);

        let mut codec = Codec::new(
            listener,
            cancel_token.clone(),
            &self.runtime,
            self.max_message_size,
        );
        while !cancel_token.is_cancelled() {
            let Some(request) = codec.next() else {
                tracing::error!("client terminated stream");
                return Ok(());
            };

            let summary = RequestSummary::from(&request);
            let Some(response) = self.app.handle(request) else {
                // `RequestDispatcher` decided to stop receiving new requests:
                info!("ABCI Application is shutting down");
                return Ok(());
            };

            if let Some(crate::proto::abci::response::Value::Exception(ex)) = response.value.clone()
            {
                tracing::error!(
                    error = ex.error,
                    request = summary.method,
                    height = summary.height,
                    round = summary.round,
                    "error processing request"
                )
            };

            codec.send(response)?;
        }

        Err(Error::Cancelled())
    }
}

/// Identifies a request in logs without its payload.
struct RequestSummary {
    method: Option<&'static str>,
    height: Option<i64>,
    round: Option<i32>,
}

impl From<&Request> for RequestSummary {
    fn from(request: &Request) -> Self {
        let (height, round) = match &request.value {
            Some(Value::PrepareProposal(r)) => (Some(r.height), Some(r.round)),
            Some(Value::ProcessProposal(r)) => (Some(r.height), Some(r.round)),
            Some(Value::ExtendVote(r)) => (Some(r.height), Some(r.round)),
            Some(Value::VerifyVoteExtension(r)) => (Some(r.height), Some(r.round)),
            Some(Value::FinalizeBlock(r)) => (Some(r.height), Some(r.round)),
            Some(Value::Query(r)) => (Some(r.height), None),
            Some(Value::LoadSnapshotChunk(r)) => (i64::try_from(r.height).ok(), None),
            _ => (None, None),
        };

        Self {
            method: request.value.as_ref().map(method_name),
            height,
            round,
        }
    }
}

impl<App: RequestDispatcher, L: Listener> Drop for GenericServer<App, L> {
    fn drop(&mut self) {
        tracing::debug!("ABCI server shut down")
    }
}
