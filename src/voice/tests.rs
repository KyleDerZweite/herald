use super::*;
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

#[tokio::test]
async fn lobby_creates_moves_and_reuses_only_owned_rooms() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?.to_string();
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let client = Client::builder()
        .proxy(addr, true)
        .ratelimiter(None)
        .build();
    let server = std::thread::spawn(move || {
        let lobby = json!({"id":"4","guild_id":"3","parent_id":"8","type":2});
        let room = json!({"id":"5","guild_id":"3","parent_id":"8","type":2});
        let voice = json!({"channel_id":"4","user_id":"6","guild_id":"3","session_id":"fixture","mute":false,"deaf":false,"self_deaf":false,"self_mute":false,"self_video":false,"suppress":false});
        for (method, route, body) in [
            ("GET", "/channels/4", lobby),
            ("POST", "/guilds/3/channels", room.clone()),
            ("GET", "/guilds/3/voice-states/6", voice.clone()),
            ("PATCH", "/guilds/3/members/6", json!({})),
            ("GET", "/guilds/3/voice-states/6", voice),
            ("PATCH", "/guilds/3/members/6", json!({})),
            ("DELETE", "/channels/5", room),
        ] {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut reader = BufReader::new(&socket);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with(method) && line.contains(route), "{line}");
            let mut size = 0;
            loop {
                line.clear();
                assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(n) = line.to_lowercase().strip_prefix("content-length: ") {
                    size = n.trim().parse().unwrap();
                }
            }
            let mut bytes = vec![0; size];
            reader.read_exact(&mut bytes).unwrap();
            if method == "POST" || method == "PATCH" {
                let payload: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                if method == "POST" {
                    assert_eq!(payload["parent_id"], "8");
                    assert_eq!(payload["type"], 2);
                } else {
                    assert_eq!(payload["channel_id"], "5");
                }
            }
            let data = body.to_string();
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",data.len(),data).unwrap();
        }
    });
    let path = PathBuf::from("target").join(format!("voice-http-{}.sqlite", std::process::id()));
    let app = App::new(1).unwrap();
    let g = Guild::new(3);
    let u = User::new(6);
    let c = Channel::new(4);
    let room = Channel::new(5);
    let mut guilds = HashMap::new();
    let _ = std::fs::remove_file(&path);
    hub(&open(&path)?, app, g, "4")?;
    for msg in [
        Update::Snapshot(g, vec![], vec![c]),
        Update::State(g, u, Some(c), Some("Test".into())),
        Update::State(g, u, Some(c), Some("Test".into())),
        Update::State(g, u, Some(room), Some("Test".into())),
        Update::Snapshot(g, vec![(u, room)], vec![c, room]),
        Update::State(g, u, Some(c), Some("Test".into())),
    ] {
        process(&client, app, &path, &mut guilds, msg).await?;
    }
    assert_eq!(guilds[&g].rooms.get(&room), Some(&u));
    cleanup(&client, app, &path, g, room).await?;
    assert!(rooms(&open(&path)?, app, g)?.is_empty());
    server.join().unwrap();
    std::fs::remove_file(path)?;
    Ok(())
}
