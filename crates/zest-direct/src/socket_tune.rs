use super::*;
use socket2::{Domain, Protocol, SockRef, Socket, Type};
const BUFFER: usize = 4 * 1024 * 1024;
fn tune(s: &Socket) -> io::Result<()> {
    s.set_send_buffer_size(BUFFER)?;
    s.set_recv_buffer_size(BUFFER)?;
    s.set_tcp_nodelay(true)
}
pub fn listener() -> io::Result<std::net::TcpListener> {
    let s = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;
    tune(&s)?;
    s.bind(&SocketAddr::from(([0, 0, 0, 0], 0)).into())?;
    s.listen(32)?;
    Ok(s.into())
}
pub fn connect(a: &SocketAddr, t: Duration) -> io::Result<TcpStream> {
    connect_from(a, t, None)
}
pub fn connect_from(
    a: &SocketAddr,
    t: Duration,
    source: Option<std::net::IpAddr>,
) -> io::Result<TcpStream> {
    let s = Socket::new(Domain::for_address(*a), Type::STREAM, Some(Protocol::TCP))?;
    tune(&s)?;
    if let Some(ip) = source {
        s.bind(&SocketAddr::new(ip, 0).into())?;
    }
    s.connect_timeout(&(*a).into(), t)?;
    Ok(s.into())
}
pub fn configure(s: &TcpStream) -> io::Result<()> {
    let socket = SockRef::from(s);
    tune(&socket)?;
    // An idle Direct peer can vanish without a FIN when the group shuts down.
    let ka = socket2::TcpKeepalive::new().with_time(Duration::from_secs(10));
    #[cfg(any(target_os = "android", target_os = "linux", windows))]
    let ka = ka.with_interval(Duration::from_secs(3));
    // Older stacks may only support a subset of the keepalive options.
    let _ = socket.set_tcp_keepalive(&ka);
    s.set_read_timeout(Some(Duration::from_secs(75)))?;
    s.set_write_timeout(Some(Duration::from_secs(75)))
}
