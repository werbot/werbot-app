use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use serde_json::Value;

pub(super) const MAX_HEADER_BYTES: usize = 64 * 1024;
pub(super) const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
const MAX_LINE_BYTES: usize = 8 * 1024;
const DRAIN_TIMEOUT: Duration = Duration::from_millis(200);
const READ_STEP: Duration = Duration::from_millis(50);
const MAX_DRAIN_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug)]
pub(super) struct Request {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub(super) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Debug)]
pub(super) struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub(super) fn json(status: u16, value: &Value) -> Self {
        Self {
            status,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: serde_json::to_vec(value).unwrap_or_default(),
        }
    }

    pub(super) fn empty(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    pub(super) fn text(status: u16, text: &str) -> Self {
        Self {
            status,
            headers: vec![("Content-Type".into(), "text/plain; charset=utf-8".into())],
            body: text.as_bytes().to_vec(),
        }
    }

    pub(super) fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReadError {
    Closed,
    BadRequest(&'static str),
    PayloadTooLarge(&'static str),
    Io,
}

pub(super) fn read_request(stream: &mut TcpStream) -> Result<Request, ReadError> {
    let mut head = Vec::new();
    let mut byte = [0_u8; 1];
    loop {
        if head.ends_with(b"\r\n\r\n") {
            break;
        }
        if head.len() >= MAX_HEADER_BYTES {
            return Err(ReadError::PayloadTooLarge("request headers too large"));
        }
        match stream.read(&mut byte) {
            Ok(0) if head.is_empty() => return Err(ReadError::Closed),
            Ok(0) => return Err(ReadError::BadRequest("incomplete request headers")),
            Ok(_) => head.push(byte[0]),
            Err(_) => return Err(ReadError::Io),
        }
    }
    let text = std::str::from_utf8(&head[..head.len() - 4])
        .map_err(|_| ReadError::BadRequest("invalid request headers"))?;
    let mut lines = text.split("\r\n");
    let request_line = lines
        .next()
        .ok_or(ReadError::BadRequest("missing request line"))?;
    let mut parts = request_line.split(' ');
    let method = parts
        .next()
        .filter(|part| !part.is_empty())
        .ok_or(ReadError::BadRequest("invalid request line"))?;
    let path = parts
        .next()
        .filter(|part| part.starts_with('/'))
        .ok_or(ReadError::BadRequest("invalid request line"))?;
    let version = parts
        .next()
        .ok_or(ReadError::BadRequest("invalid request line"))?;
    if parts.next().is_some() || version != "HTTP/1.1" {
        return Err(ReadError::BadRequest("invalid request line"));
    }

    let mut headers = Vec::new();
    for line in lines {
        let (name, value) = line
            .split_once(':')
            .ok_or(ReadError::BadRequest("invalid header"))?;
        let name = name.trim();
        if name.is_empty() || !name.bytes().all(is_token_char) {
            return Err(ReadError::BadRequest("invalid header name"));
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
    }

    let mut request = Request {
        method: method.to_string(),
        path: path.to_string(),
        headers,
        body: Vec::new(),
    };
    let chunked = match request.header("transfer-encoding") {
        Some(value) => {
            if value
                .split(',')
                .any(|part| part.trim().eq_ignore_ascii_case("chunked"))
            {
                true
            } else {
                return Err(ReadError::BadRequest("unsupported transfer encoding"));
            }
        }
        None => false,
    };
    let content_length = match request.header("content-length") {
        Some(value) if !chunked => {
            let length = value
                .parse::<usize>()
                .map_err(|_| ReadError::BadRequest("invalid content-length"))?;
            if length > MAX_BODY_BYTES {
                return Err(ReadError::PayloadTooLarge("request body too large"));
            }
            Some(length)
        }
        Some(_) => None,
        None => None,
    };
    if request.header("expect").is_some_and(|value| {
        value
            .split(',')
            .any(|part| part.trim().eq_ignore_ascii_case("100-continue"))
    }) && (chunked || content_length.is_some())
    {
        stream
            .write_all(b"HTTP/1.1 100 Continue\r\n\r\n")
            .and_then(|()| stream.flush())
            .map_err(|_| ReadError::Io)?;
    }

    if chunked {
        request.body = read_chunked(stream)?;
    } else if let Some(length) = content_length {
        let mut body = vec![0_u8; length];
        read_exact_body(stream, &mut body)?;
        request.body = body;
    }
    Ok(request)
}

fn is_token_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}

fn read_exact_body(stream: &mut TcpStream, body: &mut [u8]) -> Result<(), ReadError> {
    match stream.read_exact(body) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::UnexpectedEof => {
            Err(ReadError::BadRequest("incomplete request body"))
        }
        Err(_) => Err(ReadError::Io),
    }
}

fn read_chunked(stream: &mut TcpStream) -> Result<Vec<u8>, ReadError> {
    let mut body = Vec::new();
    loop {
        let line = read_line(stream)?;
        let size_text = line.split(';').next().unwrap_or("").trim();
        if size_text.is_empty() || !size_text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(ReadError::BadRequest("invalid chunk size"));
        }
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| ReadError::BadRequest("invalid chunk size"))?;
        if size == 0 {
            let mut trailer_bytes = 0;
            loop {
                let line = read_line(stream)?;
                trailer_bytes += line.len() + 2;
                if trailer_bytes > MAX_HEADER_BYTES {
                    return Err(ReadError::PayloadTooLarge("chunk trailers too large"));
                }
                if line.is_empty() {
                    return Ok(body);
                }
            }
        }
        let total = body
            .len()
            .checked_add(size)
            .ok_or(ReadError::PayloadTooLarge("request body too large"))?;
        if total > MAX_BODY_BYTES {
            return Err(ReadError::PayloadTooLarge("request body too large"));
        }
        let start = body.len();
        body.resize(total, 0);
        read_exact_body(stream, &mut body[start..])?;
        if !read_line(stream)?.is_empty() {
            return Err(ReadError::BadRequest("invalid chunk terminator"));
        }
    }
}

fn read_line(stream: &mut TcpStream) -> Result<String, ReadError> {
    let mut line = Vec::new();
    let mut byte = [0_u8; 1];
    loop {
        if line.ends_with(b"\r\n") {
            line.truncate(line.len() - 2);
            return String::from_utf8(line)
                .map_err(|_| ReadError::BadRequest("invalid chunk framing"));
        }
        if line.len() >= MAX_LINE_BYTES {
            return Err(ReadError::BadRequest("chunk line too long"));
        }
        match stream.read(&mut byte) {
            Ok(0) => return Err(ReadError::BadRequest("incomplete chunked body")),
            Ok(_) => line.push(byte[0]),
            Err(_) => return Err(ReadError::Io),
        }
    }
}

pub(super) fn write_response(stream: &mut TcpStream, response: &Response) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\n",
        response.status,
        reason(response.status)
    );
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if response.status != 204 {
        head.push_str(&format!("Content-Length: {}\r\n", response.body.len()));
    }
    head.push_str("Connection: close\r\n\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(&response.body)?;
    stream.flush()
}

pub(super) fn drain_remaining(stream: &mut TcpStream) {
    let _ = stream.set_read_timeout(Some(READ_STEP));
    let deadline = Instant::now() + DRAIN_TIMEOUT;
    let mut buffer = [0_u8; 8 * 1024];
    let mut drained = 0_usize;
    while drained < MAX_DRAIN_BYTES && Instant::now() < deadline {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(count) => drained += count,
        }
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        500 => "Internal Server Error",
        _ => "Status",
    }
}
