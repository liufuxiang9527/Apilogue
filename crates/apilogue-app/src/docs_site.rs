//! MOCK-06: tiny loopback static HTTP server for the published local docs site.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// A loopback-only HTTP server that serves the generated documentation site.
pub struct DocsSiteServer {
    addr: SocketAddr,
    html: Arc<Mutex<String>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl DocsSiteServer {
    pub fn start(html: String) -> Result<Self, String> {
        let listener =
            TcpListener::bind("127.0.0.1:0").map_err(|e| format!("绑定本地文档站端口失败：{e}"))?;
        let addr = listener
            .local_addr()
            .map_err(|e| format!("读取本地文档站地址失败：{e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("配置本地文档站失败：{e}"))?;
        let html = Arc::new(Mutex::new(html));
        let stop = Arc::new(AtomicBool::new(false));
        let html_for_thread = html.clone();
        let stop_for_thread = stop.clone();
        let handle = thread::spawn(move || {
            while !stop_for_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                        let _ = handle_client(&mut stream, &html_for_thread);
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(20));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            addr,
            html,
            stop,
            handle: Some(handle),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn update_html(&self, html: String) {
        if let Ok(mut guard) = self.html.lock() {
            *guard = html;
        }
    }

    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for DocsSiteServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn write_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &str, head_only: bool) {
    let response_head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(response_head.as_bytes());
    if !head_only {
        let _ = stream.write_all(body.as_bytes());
    }
    let _ = stream.flush();
}

fn handle_client(stream: &mut TcpStream, html: &Mutex<String>) -> std::io::Result<()> {
    let mut buffer = [0u8; 8192];
    let mut read = 0usize;
    loop {
        if read >= buffer.len() {
            break;
        }
        match stream.read(&mut buffer[read..]) {
            Ok(0) => break,
            Ok(n) => {
                read += n;
                if buffer[..read].windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                break;
            }
            Err(err) => return Err(err),
        }
    }
    let request = String::from_utf8_lossy(&buffer[..read]);
    let mut lines = request.lines();
    let Some(request_line) = lines.next() else {
        write_response(stream, "400 Bad Request", "text/plain; charset=utf-8", "bad request", false);
        return Ok(());
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("/");
    let path = raw_target.split('?').next().unwrap_or("/");
    let head_only = method == "HEAD";
    if method != "GET" && method != "HEAD" {
        write_response(stream, "405 Method Not Allowed", "text/plain; charset=utf-8", "method not allowed", false);
        return Ok(());
    }
    match path {
        "/" | "/index.html" => {
            let body = match html.lock() {
                Ok(guard) => guard.clone(),
                Err(poison) => poison.into_inner().clone(),
            };
            write_response(stream, "200 OK", "text/html; charset=utf-8", &body, head_only);
        }
        "/health" => {
            let body = "{\"status\":\"ok\"}";
            write_response(stream, "200 OK", "application/json; charset=utf-8", body, head_only);
        }
        "/favicon.ico" => {
            write_response(stream, "204 No Content", "image/x-icon", "", true);
        }
        _ => {
            write_response(stream, "404 Not Found", "text/plain; charset=utf-8", "not found", head_only);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn get(addr: SocketAddr, request: &str) -> String {
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    #[test]
    fn docs_site_server_serves_html_updates_and_shuts_down() {
        let mut server = DocsSiteServer::start("<h1>Apilogue Docs</h1>".into()).unwrap();
        let addr = server.local_addr();
        assert!(server.base_url().starts_with("http://127.0.0.1:"));
        let response = get(addr, "GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains("Content-Type: text/html; charset=utf-8"));
        assert!(response.contains("<h1>Apilogue Docs</h1>"));
        let head = get(addr, "HEAD /index.html HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        assert!(head.starts_with("HTTP/1.1 200 OK"));
        assert!(!head.contains("<h1>Apilogue Docs</h1>"));
        let missing = get(addr, "GET /nope HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        assert!(missing.starts_with("HTTP/1.1 404 Not Found"));
        let post = get(addr, "POST / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        assert!(post.starts_with("HTTP/1.1 405 Method Not Allowed"));
        server.update_html("<h1>Apilogue Docs v2</h1>".into());
        let updated = get(addr, "GET /?refresh=1 HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        assert!(updated.contains("<h1>Apilogue Docs v2</h1>"));
        server.shutdown();
        assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_err());
    }
}
