//! Request dispatch on the socket server: no copies of the request payload,
//! and payload-free error logs.
#![cfg(feature = "unix")]

use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    io::{Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
};

use tenderdash_abci::{
    Application, RequestDispatcher, Server, ServerBuilder,
    proto::{
        abci::{self, request, response},
        prost::Message,
    },
};

/// Size of the transaction carried by the test requests.
const PAYLOAD_SIZE: usize = 8 * 1024 * 1024;

thread_local! {
    static ALLOCATED: Cell<usize> = const { Cell::new(0) };
}

/// Counts the bytes allocated by each thread.
struct CountingAllocator;

// SAFETY: delegates to `System`; only adds per-thread bookkeeping.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATED.with(|n| n.set(n.get() + layout.size()));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATED.with(|n| n.set(n.get() + new_size.saturating_sub(layout.size())));
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

/// Bytes allocated by the current thread while running `f`.
fn allocated_by<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = ALLOCATED.with(Cell::get);
    let result = f();
    (result, ALLOCATED.with(Cell::get) - before)
}

fn prepare_proposal(height: i64, round: i32, tx: Vec<u8>) -> abci::Request {
    abci::Request {
        value: Some(request::Value::PrepareProposal(
            abci::RequestPrepareProposal {
                height,
                round,
                txs: vec![tx],
                ..Default::default()
            },
        )),
    }
}

/// Sends `request` to the server at `socket`, waits for one response and
/// disconnects.
fn send_request(socket: PathBuf, request: abci::Request) -> thread::JoinHandle<abci::Response> {
    thread::spawn(move || {
        let mut stream = UnixStream::connect(socket).expect("connect to the ABCI server");
        stream
            .write_all(&request.encode_length_delimited_to_vec())
            .expect("send request");
        let mut received = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            if let Ok(response) = abci::Response::decode_length_delimited(&received[..]) {
                return response;
            }
            let n = stream.read(&mut chunk).expect("read response");
            assert_ne!(n, 0, "server closed the connection without a response");
            received.extend_from_slice(&chunk[..n]);
        }
    })
}

/// Starts a server, connects a client sending `request`, runs `serve` on
/// the server and returns the response the client received.
fn serve<D: RequestDispatcher>(
    name: &str,
    app: D,
    request: abci::Request,
    serve: impl FnOnce(&dyn Server),
) -> abci::Response {
    let socket = std::env::temp_dir().join(format!("abci-{name}-{}.sock", std::process::id()));
    let server = ServerBuilder::new(app, &format!("unix://{}", socket.display()))
        .build()
        .expect("start the ABCI server");
    let client = send_request(socket.clone(), request);

    serve(server.as_ref());

    let response = client.join().expect("client thread");
    std::fs::remove_file(socket).ok();
    response
}

/// Answers every request with an empty `PrepareProposal` response.
struct SmallResponder;

impl RequestDispatcher for SmallResponder {
    fn handle(&self, _request: abci::Request) -> Option<abci::Response> {
        Some(abci::Response {
            value: Some(response::Value::PrepareProposal(Default::default())),
        })
    }
}

/// The server hands the decoded request to the dispatcher without copying it.
#[test]
fn server_dispatches_request_without_copying_payload() {
    let request = prepare_proposal(1, 0, vec![0xab; PAYLOAD_SIZE]);
    let mut allocated = 0;

    // The server ends with either `Ok` or `Cancelled` when the client
    // disconnects; both are fine here.
    let response = serve("no-copy", SmallResponder, request, |server| {
        allocated = allocated_by(|| server.next_client()).1;
    });

    assert!(matches!(
        response.value,
        Some(response::Value::PrepareProposal(_))
    ));
    assert!(
        allocated < PAYLOAD_SIZE / 2,
        "dispatching thread allocated {allocated} bytes for a {PAYLOAD_SIZE}-byte payload"
    );
}

/// Answers the first request with a response built in advance.
struct PreparedResponder(Mutex<Option<abci::Response>>);

impl RequestDispatcher for PreparedResponder {
    fn handle(&self, _request: abci::Request) -> Option<abci::Response> {
        self.0.lock().expect("response lock").take()
    }
}

/// The server inspects the response and sends it without copying it.
#[test]
fn server_sends_response_without_copying_payload() {
    let response = abci::Response {
        value: Some(response::Value::PrepareProposal(
            abci::ResponsePrepareProposal {
                tx_records: vec![abci::TxRecord {
                    tx: vec![0xab; PAYLOAD_SIZE],
                    ..Default::default()
                }],
                ..Default::default()
            },
        )),
    };
    let app = PreparedResponder(Mutex::new(Some(response)));
    let request = prepare_proposal(1, 0, Vec::new());
    let mut allocated = 0;

    let received = serve("no-response-copy", app, request, |server| {
        allocated = allocated_by(|| server.next_client()).1;
    });

    assert!(matches!(
        received.value,
        Some(response::Value::PrepareProposal(r)) if r.tx_records[0].tx.len() == PAYLOAD_SIZE
    ));
    assert!(
        allocated < PAYLOAD_SIZE / 2,
        "dispatching thread allocated {allocated} bytes for a {PAYLOAD_SIZE}-byte payload"
    );
}

struct DefaultApp;

impl Application for DefaultApp {}

/// The `Application` dispatcher passes the request to its method without
/// copying it.
#[test]
fn application_dispatches_request_without_copying_payload() {
    let request = prepare_proposal(1, 0, vec![0xab; PAYLOAD_SIZE]);

    let (response, allocated) = allocated_by(|| DefaultApp.handle(request));

    assert!(matches!(
        response.and_then(|r| r.value),
        Some(response::Value::PrepareProposal(_))
    ));
    assert!(
        allocated < PAYLOAD_SIZE / 2,
        "dispatching thread allocated {allocated} bytes for a {PAYLOAD_SIZE}-byte payload"
    );
}

/// Returns a response built in advance from `prepare_proposal`.
struct PreparedApp(Mutex<Option<abci::ResponsePrepareProposal>>);

impl Application for PreparedApp {
    fn prepare_proposal(
        &self,
        _request: abci::RequestPrepareProposal,
    ) -> Result<abci::ResponsePrepareProposal, abci::ResponseException> {
        Ok(self
            .0
            .lock()
            .expect("response lock")
            .take()
            .unwrap_or_default())
    }
}

/// With trace logging off, the `Application` dispatcher does not build the
/// response log text.
#[test]
fn application_skips_response_log_text_without_trace_logging() {
    let app = PreparedApp(Mutex::new(Some(abci::ResponsePrepareProposal {
        tx_records: vec![abci::TxRecord {
            tx: vec![0xab; PAYLOAD_SIZE],
            ..Default::default()
        }],
        ..Default::default()
    })));
    let request = prepare_proposal(1, 0, Vec::new());

    // `tracing` caches callsite interest process-wide, so the TRACE subscriber
    // of another test would enable the log here without an explicit local one.
    let (response, allocated) =
        tracing::subscriber::with_default(tracing::subscriber::NoSubscriber::default(), || {
            allocated_by(|| app.handle(request))
        });

    assert!(matches!(
        response.and_then(|r| r.value),
        Some(response::Value::PrepareProposal(_))
    ));
    assert!(
        allocated < PAYLOAD_SIZE / 2,
        "dispatching thread allocated {allocated} bytes for a {PAYLOAD_SIZE}-byte response"
    );
}

/// With trace logging on, the response is still logged.
#[test]
fn application_logs_response_at_trace_level() {
    let logs = LogBuffer::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .finish();

    tracing::subscriber::with_default(subscriber, || {
        DefaultApp.handle(prepare_proposal(1, 0, Vec::new()))
    });

    let logs = String::from_utf8(logs.0.lock().expect("log buffer lock").clone())
        .expect("UTF-8 log output");
    assert!(
        logs.lines()
            .any(|line| line.contains("sending ABCI response") && line.contains("response_log=")),
        "no response log in:\n{logs}"
    );
}

/// Answers every request with an exception.
struct FailingApp;

impl RequestDispatcher for FailingApp {
    fn handle(&self, _request: abci::Request) -> Option<abci::Response> {
        Some(abci::Response {
            value: Some(response::Value::Exception(abci::ResponseException {
                error: "test failure".to_string(),
            })),
        })
    }
}

/// Collects formatted log output.
#[derive(Clone, Default)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);

impl Write for LogBuffer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .expect("log buffer lock")
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// When the application answers with an exception, the server logs the
/// request type, height and round, but not the payload.
#[test]
fn server_logs_failed_request_without_payload() {
    let request = prepare_proposal(7, 3, b"tx payload".to_vec());
    let logs = LogBuffer::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();

    serve("exception-log", FailingApp, request, |server| {
        tracing::subscriber::with_default(subscriber, || server.next_client()).ok();
    });

    let logs = String::from_utf8(logs.0.lock().expect("log buffer lock").clone())
        .expect("UTF-8 log output");
    let line = logs
        .lines()
        .find(|line| line.contains("error processing request"))
        .unwrap_or_else(|| panic!("no exception log in:\n{logs}"));
    assert!(line.contains("test failure"), "{line}");
    assert!(line.contains("PrepareProposal"), "{line}");
    assert!(line.contains("height=7"), "{line}");
    assert!(line.contains("round=3"), "{line}");
    assert!(!line.contains("txs"), "payload logged: {line}");
}
