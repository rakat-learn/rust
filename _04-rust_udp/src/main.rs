use std::collections::HashMap;
use std::env;
use std::io::{self, BufRead, Write};
use std::net::{SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::thread;

type PeerMap = Arc<Mutex<HashMap<SocketAddr, String>>>;

fn main() -> io::Result<()> {
    let (bind_addr, username, mut default_peer) = parse_args()?;
    let socket = UdpSocket::bind(bind_addr)?;
    let peers: PeerMap = Arc::new(Mutex::new(HashMap::new()));
    spawn_receiver(socket.try_clone()?, Arc::clone(&peers))?;
    println!("[system] {} listening on {} (UDP).", username, socket.local_addr()?);
    run_input_loop(&socket, &username, &mut default_peer, &peers)
}

fn parse_args() -> io::Result<(SocketAddr, String, Option<SocketAddr>)> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Usage: <bind_addr> <username> [peer]"));
    }
    let bind = args[1].parse().map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let peer = args.get(3).map(|s| s.parse()).transpose()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    Ok((bind, args[2].clone(), peer))
}

fn spawn_receiver(socket: UdpSocket, peers: PeerMap) -> io::Result<()> {
    thread::spawn(move || receive_loop(&socket, &peers));
    Ok(())
}

fn receive_loop(socket: &UdpSocket, peers: &PeerMap) {
    let mut buf = [0u8; 4096];
    loop {
        if let Ok((len, src)) = socket.recv_from(&mut buf) {
            handle_packet(&buf[..len], src, peers);
        }
    }
}

fn handle_packet(data: &[u8], src: SocketAddr, peers: &PeerMap) {
    let raw = String::from_utf8_lossy(data);
    let msg = raw.trim_end_matches(&['\r', '\n'][..]);
    let (label, body) = parse_wire_message(msg, src, peers);
    println!("\r[{}] {}", label, body);
    flush_prompt();
}

fn parse_wire_message<'a>(msg: &'a str, src: SocketAddr, peers: &PeerMap) -> (String, &'a str) {
    if let Some((name, body)) = msg.strip_prefix("USER|").and_then(|r| r.split_once('|')) {
        record_peer(peers, src, name);
        return (format!("{} ({})", name, src), body);
    }
    (src.to_string(), msg)
}

fn record_peer(peers: &PeerMap, addr: SocketAddr, name: &str) {
    if let Ok(mut map) = peers.lock() {
        map.insert(addr, name.to_string());
    }
}

fn run_input_loop(
    socket: &UdpSocket,
    username: &str,
    default_peer: &mut Option<SocketAddr>,
    peers: &PeerMap,
) -> io::Result<()> {
    for line in io::stdin().lock().lines() {
        if handle_input(line?.trim(), socket, username, default_peer, peers)? {
            break;
        }
    }
    Ok(())
}

fn handle_input(
    line: &str,
    socket: &UdpSocket,
    username: &str,
    default_peer: &mut Option<SocketAddr>,
    peers: &PeerMap,
) -> io::Result<bool> {
    if line.is_empty() { return Ok(false); }
    if line == "/quit" { return Ok(true); }
    if line == "/peers" { print_peers(peers); return Ok(false); }
    dispatch_message(line, socket, username, default_peer)?;
    flush_prompt();
    Ok(false)
}

fn dispatch_message(
    line: &str,
    socket: &UdpSocket,
    username: &str,
    default_peer: &mut Option<SocketAddr>,
) -> io::Result<()> {
    if let Some(rest) = line.strip_prefix("/to ") {
        return handle_to_command(rest, socket, username, default_peer);
    }
    if let Some(target) = *default_peer {
        return send_chat_message(socket, target, username, line);
    }
    eprintln!("[error] No default peer set. Use /to <ip:port> <message>.");
    Ok(())
}

fn handle_to_command(
    rest: &str,
    socket: &UdpSocket,
    username: &str,
    default_peer: &mut Option<SocketAddr>,
) -> io::Result<()> {
    let Some((addr_str, text)) = rest.split_once(' ') else { return Ok(()); };
    let Ok(target) = addr_str.parse::<SocketAddr>() else { return Ok(()); };
    *default_peer = Some(target);
    send_chat_message(socket, target, username, text.trim())
}

fn print_peers(peers: &PeerMap) {
    let Ok(map) = peers.lock() else { return; };
    for (addr, name) in map.iter() {
        println!("  - {} @ {}", name, addr);
    }
}

fn flush_prompt() {
    print!("> ");
    let _ = io::stdout().flush();
}

fn send_chat_message(socket: &UdpSocket, target: SocketAddr, username: &str, msg: &str) -> io::Result<()> {
    let payload = format!("USER|{}|{}", username, msg);
    let sent = socket.send_to(payload.as_bytes(), target)?;
    if sent != payload.len() {
        eprintln!("[warning] Partial UDP packet sent ({}/{})", sent, payload.len());
    }
    Ok(())
}
