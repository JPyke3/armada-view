use armada_control_client::{Client, Error, Method};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

struct SocketDir(PathBuf);

impl SocketDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "avc-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create fixture directory: {error}"),
            }
        }
    }

    fn path(&self) -> PathBuf {
        self.0.join("rpc.sock")
    }
}

impl Drop for SocketDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn exchange(
    method: Method,
    args: Vec<Value>,
    expected: Value,
    response: Vec<u8>,
) -> Result<Value, Error> {
    let dir = SocketDir::new();
    let listener = UnixListener::bind(dir.path()).unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&mut stream).read_line(&mut line).unwrap();
        assert!(line.ends_with('\n'));
        assert_eq!(serde_json::from_str::<Value>(&line).unwrap(), expected);
        let _ = stream.write_all(&response);
    });
    let result = Client::at(dir.path()).call(method, args);
    server.join().unwrap();
    result
}

#[test]
fn forwards_decky_arguments_and_returns_original_result() {
    let args = json!([true, false, "113355", 100, 80, 50]);
    let expected = json!({"method": "set_rgb", "args": args});
    let reply = b"{\"ok\":true,\"result\":{\"brightness\":50,\"color\":\"113355\"}}\n";
    let result = exchange(
        Method::SetRgb,
        args.as_array().unwrap().clone(),
        expected,
        reply.to_vec(),
    );
    assert_eq!(
        result.unwrap(),
        json!({"brightness": 50, "color": "113355"})
    );
}

#[test]
fn accepts_null_and_distinguishes_unavailable_and_locked() {
    let request = json!({"method": "get_rgb", "args": []});
    let call =
        |response: &[u8]| exchange(Method::GetRgb, vec![], request.clone(), response.to_vec());
    assert_eq!(
        call(b"{\"ok\":true,\"result\":null}\n").unwrap(),
        Value::Null
    );
    assert!(matches!(
        call(b"{\"ok\":false,\"code\":\"locked\",\"error\":\"Locked\"}\n"),
        Err(Error::Locked(_))
    ));
    assert!(matches!(
        call(b"{\"ok\":false,\"code\":\"unavailable\",\"error\":\"Unsupported\"}\n"),
        Err(Error::Unavailable(_))
    ));
}

#[test]
fn rejects_invalid_or_oversize_response_frames() {
    let request = json!({"method": "get_config", "args": []});
    for response in [
        b"{\"ok\":true}\n".to_vec(),
        b"{\"ok\":true,\"result\":null}".to_vec(),
        vec![b' '; 1024 * 1024 + 1],
    ] {
        assert!(matches!(
            exchange(Method::GetConfig, vec![], request.clone(), response),
            Err(Error::Protocol(_))
        ));
    }
}

#[test]
fn absent_bridge_is_unavailable() {
    let dir = SocketDir::new();
    let result = Client::at(dir.path()).call(Method::GetConfig, vec![]);
    assert!(matches!(result, Err(Error::Unavailable(_))));
}
