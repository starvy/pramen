//! An archive on localhost, so that no test ever asks a real one.

use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use crate::Address;

#[derive(Debug, Clone)]
pub struct Answer {
    status: u16,
    location: String,
    body: Vec<u8>,
}

impl Answer {
    pub fn ok(body: &[u8]) -> Self {
        Self {
            body: body.to_owned(),
            ..Self::status(200)
        }
    }

    pub fn status(status: u16) -> Self {
        Self {
            status,
            location: String::new(),
            body: Vec::new(),
        }
    }

    pub fn with_status(self, status: u16) -> Self {
        Self { status, ..self }
    }

    pub fn moved(location: &str) -> Self {
        Self {
            location: location.to_owned(),
            ..Self::status(302)
        }
    }
}

#[derive(Default)]
struct Log {
    paths: Mutex<Vec<String>>,
    running: AtomicUsize,
    most: AtomicUsize,
}

pub struct Mock {
    base: String,
    log: Arc<Log>,
}

impl Mock {
    /// `answer` gets the path of each request.
    pub fn start(answer: impl Fn(&str) -> Answer + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (log, answer) = (Arc::new(Log::default()), Arc::new(answer));
        let shared = Arc::clone(&log);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (log, answer) = (Arc::clone(&shared), Arc::clone(&answer));
                thread::spawn(move || serve(stream, &log, &*answer));
            }
        });
        Self { base, log }
    }

    pub fn address(&self, path: &str) -> Address {
        format!("{}{path}", self.base).parse().unwrap()
    }

    /// Paths asked for so far.
    pub fn requests(&self) -> Vec<String> {
        self.log.paths.lock().unwrap().clone()
    }

    pub fn most_parallel(&self) -> usize {
        self.log.most.load(Ordering::SeqCst)
    }
}

fn serve(stream: TcpStream, log: &Log, answer: &dyn Fn(&str) -> Answer) {
    let mut reader = BufReader::new(stream);
    let mut head = String::new();
    // A connection opened but never used is not a request.
    if reader.read_line(&mut head).unwrap_or(0) == 0 {
        return;
    }
    while reader.read_line(&mut head).unwrap() > 2 {}
    assert!(head.contains("pramen/"), "we say who we are: {head}");
    let path = head.split(' ').nth(1).unwrap();
    log.paths.lock().unwrap().push(path.to_owned());

    let running = log.running.fetch_add(1, Ordering::SeqCst) + 1;
    log.most.fetch_max(running, Ordering::SeqCst);
    let answer = answer(path);
    log.running.fetch_sub(1, Ordering::SeqCst);
    let head = format!(
        "HTTP/1.1 {} Mock\r\nlocation: {}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        answer.status,
        answer.location,
        answer.body.len()
    );
    let mut stream = reader.into_inner();
    let _ = stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(&answer.body));
}

/// Just the markers; nothing here decodes images.
pub fn jpeg() -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE0];
    bytes.extend([7; 100]);
    bytes.extend([0xFF, 0xD9]);
    bytes
}
