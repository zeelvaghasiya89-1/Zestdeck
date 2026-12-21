//! Select a data path only after pairing and file approval. Keep the control
//! connection on the original route so an unreachable alternative can be skipped.
use super::*;
use std::net::{IpAddr, Ipv4Addr};
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Interface {
    ip: Ipv4Addr,
    prefix: u32,
    label: Kind,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
enum Kind {
    Wired,
    Hotspot,
    Direct,
    Wifi,
    Local,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Route {
    host: Ipv4Addr,
    client: Ipv4Addr,
}
fn local() -> Vec<Interface> {
    let mut list = vec![];
    for entry in if_addrs::get_if_addrs().unwrap_or_default() {
        let if_addrs::IfAddr::V4(a) = entry.addr else {
            continue;
        };
        let name = entry.name.to_lowercase();
        let prefix = u32::from(a.netmask).leading_ones();
        if !a.ip.is_private() || !(8..=30).contains(&prefix) {
            continue;
        }
        let label = if name.contains("p2p")
            || name.contains("wi-fi direct")
            || name.starts_with("local area connection*")
        {
            Kind::Direct
        } else if ["ap", "swlan", "softap", "wlan_ap"]
            .iter()
            .any(|p| name.starts_with(p))
        {
            Kind::Hotspot
        } else if ["eth", "enp", "usb", "ncm", "rndis"]
            .iter()
            .any(|p| name.starts_with(p))
        {
            Kind::Wired
        } else if name.starts_with("wl") || name.contains("wi-fi") || name.contains("wireless") {
            Kind::Wifi
        } else {
            continue;
        };
        list.push(Interface {
            ip: a.ip,
            prefix,
            label,
        });
    }
    list.truncate(8);
    list
}
fn candidates(primary: Route, host: &[Interface], client: &[Interface]) -> Vec<Route> {
    let mut routes = vec![primary];
    for h in host.iter().take(8) {
        for c in client.iter().take(8) {
            let p = h.prefix.max(c.prefix);
            if !(8..=30).contains(&h.prefix)
                || !(8..=30).contains(&c.prefix)
                || !h.ip.is_private()
                || !c.ip.is_private()
                || h.ip == c.ip
            {
                continue;
            }
            let mask = u32::MAX << (32 - p);
            if (u32::from(h.ip) ^ u32::from(c.ip)) & mask != 0 {
                continue;
            }
            let path = Route {
                host: h.ip,
                client: c.ip,
            };
            if !routes.contains(&path) {
                routes.push(path)
            }
            if routes.len() == 4 {
                return routes;
            }
        }
    }
    routes
}
fn best(times: &[u64]) -> usize {
    // Require a 10% speed gain to displace a working route on a short sample.
    let mut pick = 0;
    for (i, &t) in times.iter().enumerate().skip(1) {
        if t > 0 && (times[pick] == 0 || u128::from(t) * 11 < u128::from(times[pick]) * 10) {
            pick = i
        }
    }
    pick
}
fn sample(
    listener: &TcpListener,
    path: Route,
    host: bool,
    send: bool,
    key: &[u8; 32],
    port: u16,
) -> io::Result<u64> {
    let timeout = Duration::from_millis(1200);
    let mut s = if host {
        let start = Instant::now();
        loop {
            if start.elapsed() >= timeout {
                return Err(io::ErrorKind::TimedOut.into());
            }
            match listener.accept() {
                Ok((s, a)) if a.ip() == path.client && s.local_addr()?.ip() == path.host => {
                    break s
                }
                Err(e) if e.kind() != io::ErrorKind::WouldBlock => return Err(e),
                _ => thread::sleep(Duration::from_millis(2)),
            }
        }
    } else {
        socket_tune::connect_from(
            &SocketAddr::new(path.host.into(), port),
            timeout,
            Some(path.client.into()),
        )?
    };
    s.set_nonblocking(false)?;
    configure(&s)?;
    s.set_read_timeout(Some(timeout))?;
    s.set_write_timeout(Some(timeout))?;
    // Require the peer to prove possession of this batch's session key before
    // sending any probe payload. No file data travels on the test socket.
    let mine = blake3::keyed_hash(key, &[host as u8]);
    let expected = blake3::keyed_hash(key, &[(!host) as u8]);
    let mut proof = [0; 32];
    s.write_all(mine.as_bytes())?;
    s.read_exact(&mut proof)?;
    if expected != proof {
        return Err(invalid("Route authentication failed"));
    }
    let mut chunk = [0u8; 32768];
    let mut ack = [0];
    if send {
        getrandom::getrandom(&mut chunk).map_err(|_| invalid("No random data"))?;
        let now = Instant::now();
        for _ in 0..32 {
            s.write_all(&chunk)?
        }
        s.read_exact(&mut ack)?;
        if ack != [1] {
            return Err(invalid("Invalid path receipt"));
        }
        Ok(now.elapsed().as_micros().max(1) as u64)
    } else {
        for _ in 0..32 {
            s.read_exact(&mut chunk)?
        }
        s.write_all(&[1])?;
        Ok(1)
    }
}
fn exchange(s: &mut TcpStream, k: &mut Secure, v: Value) -> io::Result<Value> {
    if k.host {
        k.send(s, v)?;
        k.recv(s)
    } else {
        let other = k.recv(s)?;
        k.send(s, v)?;
        Ok(other)
    }
}
fn ipv4(ip: IpAddr) -> io::Result<Ipv4Addr> {
    if let IpAddr::V4(v) = ip {
        Ok(v)
    } else {
        Err(invalid("IPv4 required"))
    }
}
pub(super) fn open(
    listener: &TcpListener,
    s: &mut TcpStream,
    k: &mut Secure,
    send: bool,
    width: usize,
) -> io::Result<(Vec<TcpStream>, String)> {
    let (host, client) = if k.host {
        (s.local_addr()?, s.peer_addr()?)
    } else {
        (s.peer_addr()?, s.local_addr()?)
    };
    let primary = Route {
        host: ipv4(host.ip())?,
        client: ipv4(client.ip())?,
    };
    let own = local();
    let mut path = primary;
    let mut other = vec![];
    if k.auto_route {
        other = serde_json::from_value::<Vec<Interface>>(exchange(s, k, json!(own))?)?;
        let (a, b) = if k.host {
            (&own, &other)
        } else {
            (&other, &own)
        };
        let paths = candidates(primary, a, b);
        if paths.len() > 1 {
            let mut times = vec![];
            for (i, &p) in paths.iter().enumerate() {
                let key = blake3::keyed_hash(&k.root, format!("route-{}-{i}", k.batch).as_bytes());
                let time =
                    sample(listener, p, k.host, send, key.as_bytes(), host.port()).unwrap_or(0);
                let peer = exchange(s, k, json!(time))?
                    .as_u64()
                    .ok_or_else(|| invalid("Invalid path timing"))?;
                times.push(if time == 0 || peer == 0 {
                    0
                } else if send {
                    time
                } else {
                    peer
                });
            }
            path = paths[best(&times)];
        }
    }
    let mut open_path = |p: Route| -> io::Result<Vec<TcpStream>> {
        let ticket = blake3::keyed_hash(&k.root, format!("lanes-{}", k.batch).as_bytes()).to_hex();
        if k.host {
            accept_lanes(
                listener,
                s,
                SocketAddr::new(p.client.into(), client.port()),
                &ticket[..32],
                width,
            )
        } else {
            join_lanes(
                s,
                SocketAddr::new(p.host.into(), host.port()),
                &ticket[..32],
                width,
                if p == primary {
                    None
                } else {
                    Some(p.client.into())
                },
            )
        }
    };
    let mut lanes = open_path(path)?;
    if lanes.is_empty() && path != primary {
        path = primary;
        lanes = open_path(primary)?;
    }
    let (local_ip, remote_ip) = if k.host {
        (path.host, path.client)
    } else {
        (path.client, path.host)
    };
    let label = |list: &[Interface], ip| {
        list.iter()
            .find(|v| v.ip == ip)
            .map_or(Kind::Local, |v| v.label)
    };
    let kinds = [label(&own, local_ip), label(&other, remote_ip)];
    let name = if kinds.contains(&Kind::Direct) {
        "Wi-Fi Direct"
    } else if kinds.contains(&Kind::Hotspot) {
        "Hotspot"
    } else if kinds.contains(&Kind::Wired) {
        "Wired LAN"
    } else if kinds.contains(&Kind::Wifi) {
        "Wi-Fi"
    } else {
        "Local"
    };
    Ok((lanes, name.into()))
}
#[test]
fn prefer_measured_and_fall_back() {
    assert_eq!(best(&[35000, 16000]), 1);
    assert_eq!(best(&[0, 20000]), 1);
    assert_eq!(best(&[30000, 0, 29000]), 0);
    assert_eq!(best(&[0, 0]), 0);
    let p = Route {
        host: Ipv4Addr::new(10, 0, 1, 1),
        client: Ipv4Addr::new(10, 0, 1, 2),
    };
    let iface = |a, b| Interface {
        ip: Ipv4Addr::new(192, 168, a, b),
        prefix: 24,
        label: Kind::Wifi,
    };
    let paths = candidates(p, &[iface(1, 1)], &[iface(2, 2), iface(1, 1), iface(1, 3)]);
    assert_eq!(paths.len(), 2);
    assert_eq!(paths[1].client, iface(1, 3).ip);
}

#[test]
fn directional_samples_require_the_paired_key() -> io::Result<()> {
    let listener = socket_tune::listener()?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let path = Route {
        host: Ipv4Addr::LOCALHOST,
        client: Ipv4Addr::LOCALHOST,
    };
    for (send, matching) in [(true, true), (false, true), (true, false)] {
        thread::scope(|scope| {
            let host = scope.spawn(|| sample(&listener, path, true, send, &[42; 32], port));
            let key = if matching { [42; 32] } else { [43; 32] };
            let client = sample(&listener, path, false, !send, &key, port);
            let server = host.join().unwrap();
            if matching {
                assert!(server.unwrap() > 0);
                assert!(client.unwrap() > 0);
            } else {
                assert!(server.is_err() && client.is_err());
            }
        });
    }
    Ok(())
}
