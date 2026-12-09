//! Encoding/decoding mechanisms for ABCI requests and responses.
//!
//! Implements the [Tendermint Socket Protocol][tsp].
//!
//! [tsp]: https://github.com/tendermint/tendermint/blob/v0.34.x/spec/abci/client-server.md#tsp

use std::{fmt::Debug, sync::Arc};

use bytes::{Buf, BytesMut};
use futures::{SinkExt, StreamExt};
use proto::abci::{Request, Response};
use tenderdash_proto::prost::{Message, encoding::decode_varint, length_delimiter_len};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::{
        Mutex,
        mpsc::{self, Receiver, Sender},
    },
};
use tokio_util::{
    codec::{Decoder, Encoder, Framed},
    net::Listener,
};

use super::ServerRuntime;
use crate::{CancellationToken, Error, proto};

/// Length of the longest valid varint (a `u64` takes up to 10 bytes).
const MAX_VARINT_LENGTH: usize = 10;

/// Most buffer space reserved ahead of received bytes, so memory tracks what
/// the peer actually sends rather than the length it announces.
const MAX_EAGER_RESERVE: usize = 4 * 1024 * 1024;

/// Default limit, in bytes, of one ABCI message body (excluding its varint
/// length prefix) in either direction.
///
/// Matches `maxMsgSize` of Tenderdash's socket transport
/// (`abci/types/messages.go`). It also fits the largest consensus message of
/// the draft segregated witness spec (dashpay/tenderdash#1673),
/// `max_bytes + max_witness_bytes` <= 99 MiB, plus its envelope.
pub const DEFAULT_MAX_MESSAGE_SIZE: usize = 104_857_600;

/// An ABCI message exceeds the configured size limit; carried as the source
/// of an [`std::io::ErrorKind::InvalidData`] [`Error::Connection`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MessageSizeError {
    /// The peer announced a request larger than the limit.
    #[error("incoming ABCI request of {size} bytes exceeds the {limit}-byte message size limit")]
    Request { size: u64, limit: usize },
    /// The application produced a response larger than the limit.
    #[error("outgoing ABCI response of {size} bytes exceeds the {limit}-byte message size limit")]
    Response { size: u64, limit: usize },
}

impl From<MessageSizeError> for Error {
    fn from(error: MessageSizeError) -> Self {
        Error::Connection(std::io::Error::new(std::io::ErrorKind::InvalidData, error))
    }
}

pub struct Codec {
    request_rx: Receiver<Request>,
    response_tx: Sender<Response>,
}

impl Codec {
    pub(crate) fn new<L>(
        listener: Arc<Mutex<L>>,
        cancel: CancellationToken,
        runtime: &ServerRuntime,
        max_message_size: usize,
    ) -> Self
    where
        L: Listener + Send + Sync + 'static,
        L::Addr: Send + Debug,
        L::Io: Send,
    {
        let (request_tx, request_rx) = mpsc::channel::<proto::abci::Request>(1);
        let (response_tx, response_rx) = mpsc::channel::<proto::abci::Response>(1);

        runtime.handle.spawn(Self::worker(
            listener,
            request_tx,
            response_rx,
            cancel,
            max_message_size,
        ));

        Self {
            request_rx,
            response_tx,
        }
    }

    /// Worker that bridges data between async streams and sync processing code.
    ///
    /// ## Error handling
    ///
    /// Any error will cause disconnect
    async fn worker<L>(
        listener: Arc<Mutex<L>>,
        request_tx: Sender<proto::abci::Request>,
        response_rx: Receiver<proto::abci::Response>,
        cancel: CancellationToken,
        max_message_size: usize,
    ) where
        L: Listener + Send + Sync,
        L::Addr: Debug,
    {
        let mut listener = listener.lock().await;
        tracing::trace!("listening for new connection");

        let (stream, address) = tokio::select! {
            conn = listener.accept() => match conn {
                Ok(r) => r,
                Err(error) => {
                    tracing::error!(?error, "cannot accept connection");
                    cancel.cancel();
                    return;
                },
            },
            _ = cancel.cancelled() => return,
        };

        tracing::info!(?address, "accepted connection");

        let stream = Box::pin(stream);
        let codec = Framed::new(stream, Coder::new(max_message_size));

        Self::process_worker_queues(codec, request_tx, response_rx, cancel).await;
    }

    /// Worker that moves messages between codec and requests and responses
    /// queues.
    ///
    /// Reads messages from ABCI Client from `codec`, sends them to Tenderdash
    /// via `request_tx`, receives Tenderdash responses from `response_rx`
    /// and forwards to
    ///
    /// ## Error handling
    ///
    /// On error, it cancels the `cancel` [CancellationToken] and exits.
    /// It causes `response_rx` to be closed.
    async fn process_worker_queues<L: AsyncRead + AsyncWrite + Unpin>(
        mut codec: Framed<L, Coder>,
        request_tx: Sender<proto::abci::Request>,
        mut response_rx: Receiver<proto::abci::Response>,
        cancel: CancellationToken,
    ) {
        loop {
            tokio::select! {
                // Only read next message if we have capacity in request_tx to process it.
                // Otherwise, we might block the codec worker on request_tx.send() and never
                // process the next message from the response_rx stream.
                request = codec.next(), if request_tx.capacity() > 0 => match request {
                    Some(Ok(i)) => {
                        if let Err(error) = request_tx.try_send(i) {
                            tracing::error!(?error, "unable to forward request for processing");
                            cancel.cancel();
                        }
                    },
                    Some(Err(error)) => {
                        tracing::error!(reason = %error_chain(&error), ?error, "unable to read request from tenderdash");
                        cancel.cancel();
                    },
                    None => {
                        tracing::warn!("client connection terminated");
                        cancel.cancel();
                    },
                },
                response = response_rx.recv() => match response{
                    Some(msg) => {
                        if let Err(error) =   codec.send(msg).await {
                            tracing::error!(reason = %error_chain(&error), ?error, "unable to send response to tenderdash");
                            cancel.cancel();
                        }
                    },
                    None => {
                        tracing::warn!("client connection terminated");
                        cancel.cancel();
                    }
                },
                _ = cancel.cancelled() => {
                    tracing::debug!("codec worker shutting down");
                    return; // stop processing
                }
            }
        }
    }

    pub fn next(&mut self) -> Option<Request> {
        self.request_rx.blocking_recv()
    }

    pub fn send(&self, value: Response) -> Result<(), Error> {
        self.response_tx.blocking_send(value).map_err(|_| {
            // channel closed, `process_worker_queues` either errored or cancelled
            Error::Cancelled()
        })
    }
}

/// Length-delimited protobuf codec bounding each message body to
/// `max_message_size` bytes.
pub struct Coder {
    max_message_size: usize,
}

impl Coder {
    pub fn new(max_message_size: usize) -> Self {
        Self { max_message_size }
    }
}

impl Decoder for Coder {
    type Error = Error;
    type Item = proto::abci::Request;

    fn decode(&mut self, src: &mut BytesMut) -> Result<Option<Self::Item>, Self::Error> {
        let mut body = &src[..];
        let announced = match decode_varint(&mut body) {
            Ok(len) => len,
            Err(_) if is_incomplete_varint(src) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let encoded_len = usize::try_from(announced)
            .ok()
            .filter(|len| *len <= self.max_message_size)
            .ok_or(MessageSizeError::Request {
                size: announced,
                limit: self.max_message_size,
            })?;
        let delim_len = src.len() - body.len();

        if body.len() < encoded_len {
            src.reserve((encoded_len - body.len()).min(MAX_EAGER_RESERVE));
            return Ok(None);
        }

        src.advance(delim_len);
        let message = src.split_to(encoded_len).freeze();
        Ok(Some(proto::abci::Request::decode(message)?))
    }
}

/// `error` followed by its sources, separated by `: `.
fn error_chain(error: &Error) -> String {
    let mut chain = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        chain = format!("{chain}: {cause}");
        source = cause.source();
    }
    chain
}

/// Whether `buf` is the start of a varint whose terminating byte has not
/// arrived yet.
fn is_incomplete_varint(buf: &[u8]) -> bool {
    buf.len() < MAX_VARINT_LENGTH && buf.iter().all(|byte| byte & 0x80 != 0)
}

impl Encoder<proto::abci::Response> for Coder {
    type Error = Error;

    fn encode(
        &mut self,
        message: proto::abci::Response,
        dst: &mut BytesMut,
    ) -> Result<(), Self::Error> {
        let encoded_len = message.encoded_len();
        if encoded_len > self.max_message_size {
            return Err(MessageSizeError::Response {
                size: encoded_len as u64,
                limit: self.max_message_size,
            }
            .into());
        }

        dst.reserve(length_delimiter_len(encoded_len) + encoded_len);
        message.encode_length_delimited(dst)?;
        Ok(())
    }
}

#[cfg(test)]
mod test {
    use bytes::BytesMut;
    use tenderdash_proto::{abci, prost::Message};
    use tokio::{io::AsyncWriteExt, sync::mpsc};
    use tokio_util::{
        codec::{Decoder, Encoder},
        sync::CancellationToken,
    };

    use super::{
        Coder, DEFAULT_MAX_MESSAGE_SIZE, MAX_EAGER_RESERVE, MessageSizeError, error_chain,
    };
    use crate::Error;

    const LIMIT: usize = 1024;

    /// Echo text making the whole message encode to exactly `size` bytes.
    fn echo_text(size: usize, encoded_len: impl Fn(String) -> usize) -> String {
        let mut len = size;
        loop {
            let overshoot = encoded_len("x".repeat(len))
                .checked_sub(size)
                .expect("no echo text of the requested size");
            if overshoot == 0 {
                return "x".repeat(len);
            }
            len -= overshoot;
        }
    }

    fn request_of_size(size: usize) -> abci::Request {
        let request = |message| abci::Request {
            value: Some(abci::request::Value::Echo(abci::RequestEcho { message })),
        };
        request(echo_text(size, |m| request(m).encoded_len()))
    }

    fn response_of_size(size: usize) -> abci::Response {
        let response = |message| abci::Response {
            value: Some(abci::response::Value::Echo(abci::ResponseEcho { message })),
        };
        response(echo_text(size, |m| response(m).encoded_len()))
    }

    fn size_error(error: Error) -> MessageSizeError {
        let Error::Connection(io) = error else {
            panic!("expected a connection error, got {error:?}");
        };
        assert_eq!(io.kind(), std::io::ErrorKind::InvalidData);
        io.get_ref()
            .and_then(|e| e.downcast_ref::<MessageSizeError>())
            .cloned()
            .expect("MessageSizeError source")
    }

    #[test]
    fn decode_accepts_request_of_exactly_the_limit() {
        let request = request_of_size(LIMIT);
        let mut src = BytesMut::from(&request.encode_length_delimited_to_vec()[..]);

        let decoded = Coder::new(LIMIT).decode(&mut src).unwrap();

        assert_eq!(decoded, Some(request));
        assert!(src.is_empty());
    }

    #[test]
    fn decode_rejects_request_one_byte_over_the_limit() {
        let encoded = request_of_size(LIMIT + 1).encode_length_delimited_to_vec();
        let mut src = BytesMut::from(&encoded[..]);

        let error = Coder::new(LIMIT).decode(&mut src).unwrap_err();

        assert_eq!(
            size_error(error),
            MessageSizeError::Request {
                size: LIMIT as u64 + 1,
                limit: LIMIT
            }
        );
    }

    #[test]
    fn decode_rejects_oversize_prefix_before_the_body_arrives() {
        for (announced, limit) in [
            (LIMIT as u64 + 1, LIMIT),
            (u64::MAX, LIMIT),
            (
                DEFAULT_MAX_MESSAGE_SIZE as u64 + 1,
                DEFAULT_MAX_MESSAGE_SIZE,
            ),
        ] {
            let mut src = BytesMut::new();
            tenderdash_proto::prost::encoding::encode_varint(announced, &mut src);

            let error = Coder::new(limit).decode(&mut src).unwrap_err();

            assert_eq!(
                size_error(error),
                MessageSizeError::Request {
                    size: announced,
                    limit
                }
            );
        }
    }

    #[test]
    fn decode_buffers_ahead_at_most_max_eager_reserve() {
        let mut src = BytesMut::new();
        tenderdash_proto::prost::encoding::encode_varint(4 * MAX_EAGER_RESERVE as u64, &mut src);

        let decoded = Coder::new(usize::MAX).decode(&mut src).unwrap();

        assert_eq!(decoded, None);
        assert!(src.capacity() <= 2 * MAX_EAGER_RESERVE);
    }

    #[test]
    fn error_chain_shows_the_size_limit() {
        let error = Error::from(MessageSizeError::Request {
            size: 17,
            limit: 16,
        });

        assert_eq!(
            error_chain(&error),
            "connection error: incoming ABCI request of 17 bytes exceeds the 16-byte message size \
             limit"
        );
    }

    #[test]
    fn decode_reassembles_requests_arriving_byte_by_byte() {
        let requests = [request_of_size(200), request_of_size(LIMIT)];
        let wire: Vec<u8> = requests
            .iter()
            .flat_map(|r| r.encode_length_delimited_to_vec())
            .collect();
        let mut coder = Coder::new(LIMIT);
        let mut src = BytesMut::new();
        let mut decoded = Vec::new();

        for byte in wire {
            src.extend_from_slice(&[byte]);
            if let Some(request) = coder.decode(&mut src).unwrap() {
                decoded.push(request);
            }
        }

        assert_eq!(decoded, requests);
        assert!(src.is_empty());
    }

    #[test]
    fn decode_waits_for_incomplete_prefix_and_rejects_malformed_one() {
        let mut coder = Coder::new(LIMIT);

        let mut partial = BytesMut::from(&[0xff; 9][..]);
        assert_eq!(coder.decode(&mut partial).unwrap(), None);

        let mut overlong = BytesMut::from(&[0xff; 10][..]);
        assert!(matches!(
            coder.decode(&mut overlong).unwrap_err(),
            Error::Decode(_)
        ));
    }

    #[test]
    fn decode_accepts_zero_length_frame() {
        let mut src = BytesMut::from(&[0u8][..]);

        let decoded = Coder::new(LIMIT).decode(&mut src).unwrap();

        assert_eq!(decoded, Some(abci::Request::default()));
        assert!(src.is_empty());
    }

    #[test]
    fn encode_accepts_response_of_exactly_the_limit() {
        let response = response_of_size(LIMIT);
        let mut dst = BytesMut::new();

        Coder::new(LIMIT)
            .encode(response.clone(), &mut dst)
            .unwrap();

        assert_eq!(&dst[..], &response.encode_length_delimited_to_vec()[..]);
    }

    #[test]
    fn encode_rejects_response_one_byte_over_the_limit() {
        let mut dst = BytesMut::new();

        let error = Coder::new(LIMIT)
            .encode(response_of_size(LIMIT + 1), &mut dst)
            .unwrap_err();

        assert_eq!(
            size_error(error),
            MessageSizeError::Response {
                size: LIMIT as u64 + 1,
                limit: LIMIT
            }
        );
        assert!(dst.is_empty());
    }

    /// Request and response at the default limit, Tenderdash's `maxMsgSize`.
    #[test]
    fn default_limit_carries_messages_of_exactly_the_limit() {
        let mut coder = Coder::new(DEFAULT_MAX_MESSAGE_SIZE);

        let request = request_of_size(DEFAULT_MAX_MESSAGE_SIZE);
        let mut src = BytesMut::from(&request.encode_length_delimited_to_vec()[..]);
        assert_eq!(coder.decode(&mut src).unwrap(), Some(request));

        let response = response_of_size(DEFAULT_MAX_MESSAGE_SIZE);
        let mut dst = BytesMut::new();
        coder.encode(response.clone(), &mut dst).unwrap();
        assert_eq!(
            abci::Response::decode_length_delimited(dst.freeze()).unwrap(),
            response
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    /// Test if a bug in the codec receiving 2 requests without a response in
    /// between is fixed.
    async fn test_codec_msg_msg_resp() {
        tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .with_ansi(true)
            .try_init()
            .ok();

        let (request_tx, mut request_rx) = mpsc::channel::<abci::Request>(1);
        let (response_tx, response_rx) = mpsc::channel::<abci::Response>(1);
        let cancel = CancellationToken::new();

        let (mut client, server) = tokio::io::duplex(10240);

        let codec = tokio_util::codec::Framed::new(
            server,
            super::Coder::new(super::DEFAULT_MAX_MESSAGE_SIZE),
        );

        let worker_cancel = cancel.clone();
        let hdl = tokio::spawn(super::Codec::process_worker_queues(
            codec,
            request_tx,
            response_rx,
            worker_cancel,
        ));

        // We send 2 requests over the wire
        for n_requests in 0..5 {
            let encoded = abci::Request {
                value: Some(abci::request::Value::Echo(abci::RequestEcho {
                    message: format!("hello {}", n_requests),
                })),
            }
            .encode_length_delimited_to_vec();

            client.write_all(&encoded).await.unwrap();
        }

        // Now, wait till the codec has processed the requests
        // The bug we fixed was that the codec would not process the second request
        // until a response was sent.
        // If the bug is still present, the test should report error here.
        tokio::time::sleep(tokio::time::Duration::from_millis(10)).await;

        // Then, we read one request
        tracing::debug!("MAIN THREAD: reading request 1");
        request_rx.recv().await.expect("dequeue request 1");
        tracing::debug!("MAIN THREAD: dequeued request 1");

        //  Then, we send a response
        tracing::debug!("MAIN THREAD: sending response 1");
        response_tx
            .send(abci::Response {
                value: Some(abci::response::Value::Echo(abci::ResponseEcho {
                    message: "hello".to_string(),
                })),
            })
            .await
            .expect("enqueue response 1");
        tracing::debug!("MAIN THREAD: enqueued response 1");

        // Then, we read second request
        tracing::debug!("MAIN THREAD: reading request 2");
        request_rx.recv().await.expect("dequeue request 2");
        tracing::debug!("MAIN THREAD: dequeued request 2");

        // Success :)

        // Cleanup
        cancel.cancel();
        hdl.await.unwrap();
    }
}
