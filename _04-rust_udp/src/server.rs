use std::net::UdpSocket;

fn main() -> std::io::Result<()> {
    // Bind socket ke alamat dan port lokal
    let socket = UdpSocket::bind("127.0.0.1:8080")?;
    println!("UDP Server berjalan di 127.0.0.1:8080...");

    let mut buf = [0u8; 1024];

    loop {
        // Menerima data beserta alamat pengirim
        let (amt, src) = socket.recv_from(&mut buf)?;
        let pesan = String::from_utf8_lossy(&buf[..amt]);
        println!("Diterima dari {}: {}", src, pesan);

        // Kirim balasan kembali ke pengirim
        let balasan = format!("Echo: {}", pesan);
        socket.send_to(balasan.as_bytes(), src)?;
    }
}
