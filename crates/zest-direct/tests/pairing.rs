use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
use zest_direct::session::Session;
fn next(s: &Session, kind: &str) -> Value {
    loop {
        let v = s
            .events
            .recv_timeout(Duration::from_secs(30))
            .expect("session timed out");
        if v["event"] == kind {
            return v;
        }
        assert!(
            matches!(v["event"].as_str(), Some("progress" | "status")),
            "Expected {kind}: {v}"
        );
    }
}
fn join(a: &Session, b: &Session, key: &Value) {
    b.commands
        .send(json!({"op":"join","address":format!("127.0.0.1:{}",a.port),"key":key}))
        .unwrap();
}
fn reply(a: &Session, v: &Value, yes: bool) {
    a.commands
        .send(json!({"op":"answer","id":v["id"],"yes":yes}))
        .unwrap();
}
fn run(mib: usize) {
    let dir = std::env::temp_dir().join(format!("zest-bench-{}-{}", std::process::id(), mib));
    fs::create_dir(&dir).unwrap();
    let a = Session::start("Alpha".into(), dir.clone(), false).unwrap();
    let b = Session::start("Beta".into(), dir.clone(), false).unwrap();
    let mut ready = next(&a, "ready");
    next(&b, "ready");
    let wrong = if ready["pin"] == "0000" {
        "0001"
    } else {
        "0000"
    };
    join(&a, &b, &json!(wrong));
    next(&b, "status");
    assert!(next(&b, "status")["message"]
        .as_str()
        .unwrap()
        .contains("incorrect"));
    let src = dir.join("fixture");
    let mut bytes = vec![0u8; mib * 1024 * 1024];
    for (i, part) in bytes.chunks_mut(8).enumerate() {
        part.copy_from_slice(&(i as u64).wrapping_mul(678913104323).to_le_bytes());
    }
    if mib > 1 {
        getrandom::getrandom(&mut bytes).unwrap();
    }
    fs::write(&src, &bytes).unwrap();
    for key in ["pin", "token"] {
        join(&a, &b, &ready[key]);
        let q = next(&a, "pair");
        reply(&a, &q, true);
        assert_eq!(next(&a, "connected")["name"], "Beta");
        assert_eq!(next(&b, "connected")["name"], "Alpha");
        for (tx, rx) in [(&a, &b), (&b, &a)] {
            let offer =
                json!({"op":"send","files":[{"path":src,"name":"sample.bin","size":bytes.len()}]});
            tx.commands.send(offer.clone()).unwrap();
            let v = next(rx, "offer");
            reply(rx, &v, false);
            next(tx, "failed");
            tx.commands.send(offer).unwrap();
            let v = next(rx, "offer");
            let t = Instant::now();
            reply(rx, &v, true);
            let saved = next(rx, "saved");
            let path = PathBuf::from(saved["paths"][0].as_str().unwrap());
            let sent = next(tx, "sent");
            for event in [saved, sent] {
                let p = event["profile"].as_str().unwrap();
                assert!(p.contains("Sender") && p.contains("Receiver"));
                if mib == 128 {
                    assert!(p.starts_with(if key == "pin" {
                        "6 streams"
                    } else {
                        "4 streams"
                    }));
                }
            }
            let rate = bytes.len() as f64 / 1e6 / t.elapsed().as_secs_f64();
            assert_eq!(fs::read(&path).unwrap() == bytes, true);
            println!("{key} {mib} MiB verified {rate:.2} MB/s");
            fs::remove_file(path).unwrap();
        }
        a.commands.send(json!({"op":"leave"})).unwrap();
        next(&a, "disconnected");
        next(&b, "disconnected");
        let old = ready;
        ready = next(&a, "ready");
        next(&b, "ready");
        assert_ne!(ready["token"], old["token"]);
    }
    fs::remove_file(src).unwrap();
    fs::remove_dir(dir).unwrap();
}
#[test]
fn pair_both_ways() {
    run(1)
}
#[test]
#[ignore = "large loopback benchmark"]
fn rate() {
    run(128)
}

#[test]
fn cancel_without_repairing() {
    let dir = std::env::temp_dir().join(format!("zd-cancel-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let a = Session::start("a".into(), dir.clone(), false).unwrap();
    let b = Session::start("b".into(), dir.clone(), false).unwrap();
    let src = dir.join("source");
    let bytes = vec![11u8; 65 * 1024 * 1024 + 103];
    fs::write(&src, &bytes).unwrap();
    let ready = next(&a, "ready");
    next(&b, "ready");
    join(&a, &b, &ready["pin"]);
    reply(&a, &next(&a, "pair"), true);
    assert_eq!(next(&a, "connected")["canCancel"], true);
    next(&b, "connected");
    let send = |tx: &Session, rx: &Session, size: usize| {
        tx.commands
            .send(json!({"op":"send","files":[{"path":src,"name":"copy.zip","size":size}]}))
            .unwrap();
        next(rx, "offer")
    };
    a.commands
        .send(
            json!({"op":"send","files":[{"path":dir.join("missing"),"name":"missing","size":123}]}),
        )
        .unwrap();
    next(&a, "failed");
    let first = send(&a, &b, bytes.len());
    a.cancel.stop();
    next(&a, "cancelled");
    next(&b, "cancelled");
    reply(&b, &first, true); // a stale answer cannot authorize the next batch
    for (tx, rx, side) in [(&a, &b, &a), (&b, &a, &a)] {
        reply(rx, &send(tx, rx, bytes.len()), true);
        next(rx, "progress");
        side.cancel.stop();
        next(tx, "cancelled");
        next(rx, "cancelled");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }
    for (tx, rx, size) in [(&a, &b, bytes.len()), (&b, &a, 128)] {
        fs::write(&src, &bytes[..size]).unwrap();
        reply(rx, &send(tx, rx, size), true);
        next(rx, "saved");
        next(tx, "sent");
        let dest = dir.join("copy.zip");
        assert!(fs::read(&dest).unwrap() == bytes[..size]);
        fs::remove_file(dest).unwrap();
    }
    a.commands.send(json!({"op":"leave"})).unwrap();
    next(&a, "disconnected");
    next(&b, "disconnected");
    fs::remove_file(src).unwrap();
    fs::remove_dir(dir).unwrap();
}
