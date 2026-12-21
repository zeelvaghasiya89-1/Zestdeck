//! Bounded rate-limited `/24` subnet TCP probe fallback when mDNS multicast is blocked.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::Semaphore;

/// Probe a `/24` subnet for open listeners on `port` with bounded concurrency.
pub async fn scan_subnet_for_port(
    base_ip: Ipv4Addr,
    port: u16,
    max_concurrent: usize,
    timeout: Duration,
) -> Vec<SocketAddr> {
    let octets = base_ip.octets();
    let sem = Arc::new(Semaphore::new(max_concurrent.max(1)));
    let mut handles = Vec::with_capacity(254);

    for host in 1u8..=254 {
        if host == octets[3] {
            continue;
        }
        let target = SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(octets[0], octets[1], octets[2], host),
            port,
        ));
        let sem_clone = Arc::clone(&sem);
        handles.push(tokio::spawn(async move {
            let Ok(_permit) = sem_clone.acquire().await else {
                return None;
            };
            match tokio::time::timeout(timeout, TcpStream::connect(target)).await {
                Ok(Ok(_stream)) => Some(target),
                _ => None,
            }
        }));
    }

    let mut found = Vec::new();
    for handle in handles {
        if let Ok(Some(addr)) = handle.await {
            found.push(addr);
        }
    }
    found
}
