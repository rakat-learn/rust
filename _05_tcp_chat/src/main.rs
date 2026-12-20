use std::collections::HashMap;
use std::env;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

type ClientMap = Arc<Mutex<HashMap<SocketAddr, TcpStream>>>;

fn main() -> io::Result<()> {
    let (mode, addr, name) = parse_args()?;
    match mode.as_str() {
        "server" => run_server(addr),
        "client" => run_client(addr, &name),
        _ => Err(io::Error::new(io::ErrorKind::InvalidInput, "Use server or client")),
    }
}

fn parse_args() -> io::Result<(String, SocketAddr, String)> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Usage: <server|client> <addr> [name]"));
    }
    let addr = args[2].parse().map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let name = args.get(3).cloned().unwrap_or_else(|| "Anon".to_string());
    Ok((args[1].clone(), addr, name))
}

fn run_server(addr: SocketAddr) -> io::Result<()> {
    let listener = TcpListener::bind(addr)?;
    let clients: ClientMap = Arc::new(Mutex::new(HashMap::new()));
    println!("[server] Listening on {} (TCP)", listener.local_addr()?);
    accept_clients(listener, clients)
}

fn accept_clients(listener: TcpListener, clients: ClientMap) -> io::Result<()> {
    for stream in listener.incoming() {
        let stream = stream?;
        let peer = stream.peer_addr()?;
        register_client(&clients, peer, &stream);
        spawn_client_reader(stream, peer, Arc::clone(&clients));
    }
    Ok(())
}

fn register_client(clients: &ClientMap, peer: SocketAddr, stream: &TcpStream) {
    if let (Ok(mut map), Ok(clone)) = (clients.lock(), stream.try_clone()) {
        map.insert(peer, clone);
        println!("[server] Connected: {}", peer);
    }
}

fn spawn_client_reader(stream: TcpStream, peer: SocketAddr, clients: ClientMap) {
    thread::spawn(move || read_client_loop(stream, peer, &clients));
}

fn read_client_loop(stream: TcpStream, peer: SocketAddr, clients: &ClientMap) {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    while read_line_ok(&mut reader, &mut line) {
        broadcast_line(clients, peer, line.trim_end());
        line.clear();
    }
    remove_client(clients, peer);
}

fn read_line_ok(reader: &mut BufReader<TcpStream>, out: &mut String) -> bool {
    matches!(reader.read_line(out), Ok(n) if n > 0)
}

fn broadcast_line(clients: &ClientMap, sender: SocketAddr, msg: &str) {
    let Ok(mut map) = clients.lock() else { return; };
    let payload = format!("{}\n", msg);
    map.retain(|addr, stream| *addr == sender || write_all_ok(stream, payload.as_bytes()));
}

fn write_all_ok(stream: &mut TcpStream, bytes: &[u8]) -> bool {
    stream.write_all(bytes).is_ok()
}

fn remove_client(clients: &ClientMap, peer: SocketAddr) {
    if let Ok(mut map) = clients.lock() {
        map.remove(&peer);
        println!("[server] Disconnected: {}", peer);
    }
}

fn run_client(addr: SocketAddr, name: &str) -> io::Result<()> {
    let mut stream = TcpStream::connect(addr)?;
    spawn_server_reader(stream.try_clone()?);
    println!("[client] Connected as {} to {}", name, addr);
    send_stdin_loop(&mut stream, name)
}

fn spawn_server_reader(stream: TcpStream) {
    thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        while read_line_ok(&mut reader, &mut line) {
            print_incoming(line.trim_end());
            line.clear();
        }
    });
}

fn print_incoming(raw: &str) {
    let (label, body) = parse_frame(raw);
    println!("\r[{}] {}", label, body);
    flush_prompt();
}

fn parse_frame(raw: &str) -> (&str, &str) {
    if let Some((name, body)) = raw.strip_prefix("USER|").and_then(|r| r.split_once('|')) {
        return (name, body);
    }
    ("peer", raw)
}

fn send_stdin_loop(stream: &mut TcpStream, name: &str) -> io::Result<()> {
    for line in io::stdin().lock().lines() {
        let text = line?;
        if handle_client_line(stream, name, text.trim())? {
            break;
        }
    }
    Ok(())
}

fn handle_client_line(stream: &mut TcpStream, name: &str, text: &str) -> io::Result<bool> {
    if text.is_empty() { return Ok(false); }
    if text == "/quit" { return Ok(true); }
    let frame = format!("USER|{}|{}\n", name, text);
    stream.write_all(frame.as_bytes())?;
    flush_prompt();
    Ok(false)
}

fn flush_prompt() {
    print!("> ");
    let _ = io::stdout().flush();
}
