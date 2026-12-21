//! Exercise a local ADB forward on port 39521. Enter the emulator's PIN on stdin.
use serde_json::json;
use std::{fs, io, time::Duration};
use zest_direct::session::Session;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("zd-smoke-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let mut pin = String::new();
    io::stdin().read_line(&mut pin)?;
    let s = Session::start("ZestDeck Test".into(), dir.clone(), false)?;
    let path = dir.join("fixture.bin");
    let bytes = (0..(16 * 1024 * 1024 + 15))
        .map(|i| (i % 251) as u8)
        .collect::<Vec<_>>();
    fs::write(&path, &bytes)?;
    s.commands
        .send(json!({"op":"join","address":"127.0.0.1:39521","key":pin.trim()}))?;
    // With --cancel-check, cancel the first return offer on Android, then retry.
    let mut pending_cancel = std::env::args().any(|s| s == "--cancel-check");
    loop {
        let v = s.events.recv_timeout(Duration::from_secs(150))?;
        let kind = v["event"].as_str().unwrap_or("");
        println!("{} {}", kind, v["message"]);
        match kind {
            "connected" => s.commands.send(json!({"op":"send","files":[{"path":path,"size":bytes.len(),"name":"ZestV2Test.zip"}]}))?,
            "offer" if pending_cancel => println!("Cancel the pending send on Android"),
            "cancelled" => pending_cancel=false,
            "offer" => {
                let name=v["files"][0]["name"].as_str().unwrap_or_default();
                let allowed = v["files"].as_array().is_some_and(|f|f.len()==1)
                    && ((name=="Note.txt" && v["bytes"]==8)
                    || (name.starts_with("ZestV2Test") && v["bytes"]==bytes.len()));
                s.commands.send(json!({"op":"answer","yes":allowed,"id":v["id"]}))?;
            }
            "saved" => {
                let data=fs::read(v["paths"][0].as_str().unwrap())?;
                assert!(!pending_cancel);assert!(data==b"zesttest" || data==bytes);
                println!("Verified {} bytes returned",data.len());
                break
            }
            "disconnected"|"failed"|"pair"=>return Err("Test stopped".into()),
            _=>{}
        }
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}
