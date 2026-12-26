//! Project Crystal roster and world entry for the local Mac server. The window receives display data only.
use crate::net::{
    lobby::{Character, Lobby},
    pol::{self, polpro::Tables},
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::io::{IsTerminal, Read};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Login {
    id: String,
    password: String,
}

#[derive(Serialize)]
pub struct Row {
    name: String,
    world: String,
    level: u8,
    job: u8,
    zone: u16,
    reason: &'static str,
}

pub fn rows(chars: &[Character], records: &[[u8; 140]], worlds: &[(u32, String)], tables: &Tables) -> Vec<Row> {
    chars
        .iter()
        .zip(records)
        .filter(|(c, _)| !c.is_empty_slot())
        .map(|(c, r)| {
            let sub = u32::from_le_bytes(r[4..8].try_into().unwrap());
            let world = sub >> 16;
            let mut matches = tables.entries.iter().filter(|e| e.used && e.product == 1 && e.ids[1] == c.content_id);
            let entry = matches.next();
            let reason = if c.rename_required {
                "Rename required"
            } else if c.status != 1 || c.content_id == 0 || sub & 65535 == 0 || r[11] != 0 {
                "Unavailable"
            } else if chars.iter().filter(|other| other.content_id == c.content_id).count() != 1
                || matches.next().is_some()
            {
                "Ambiguous content ID"
            } else if !worlds.iter().any(|(n, name)| *n == world && name == &c.world) {
                "World mismatch"
            } else if let Some(e) = entry {
                if e.ids != [sub, c.content_id, 0] {
                    "Profile mismatch"
                } else if !e.linked || !tables.handles.get(e.handle as usize).copied().unwrap_or_default() {
                    "No linked handle"
                } else {
                    ""
                }
            } else {
                "Missing profile entry"
            };
            Row {
                name: c.name.clone(),
                world: c.world.clone(),
                level: c.main_level,
                job: c.main_job,
                zone: c.zone,
                reason,
            }
        })
        .collect()
}

fn authenticate(input: Login) -> Result<(crate::net::lobby::Session, pol::Pol)> {
    let id = input.id.trim().to_ascii_uppercase();
    ensure!(id.len() == 8 && pol::chat::pol_id_value(&id).is_some(), "Use your eight-character Crystal PlayOnline ID.");
    ensure!(
        !input.password.is_empty() && input.password.len() <= 15 && input.password.is_ascii(),
        "Use a Crystal password of 1 to 15 ASCII characters."
    );
    let credentials = pol::Credentials {
        pol_id: id,
        pol_password: input.password,
        se_id: String::new(),
        se_password: String::new(),
        otp: None,
    };
    pol::crystal_login(&credentials).map_err(|e| {
        // Only display fixed messages. Server replies can contain private session data.
        let detail = e.root_cause().to_string();
        let message = if e.to_string() != "PlayOnline chat sign-in" {
            "Crystal profile sign-in failed. Check POLProfile and your handle."
        } else if detail.contains("incorrect") || detail.contains("(POL-20") {
            "Crystal refused the sign-in. Check your local PlayOnline account."
        } else if detail.contains("greeting") || detail.contains("session key") {
            "Crystal chat handshake failed before account verification."
        } else if let Some(err) = e.downcast_ref::<std::io::Error>() {
            match err.kind() {
                std::io::ErrorKind::ConnectionRefused => "POLAuth is offline. Start Crystal Server on this Mac.",
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
                    "Timed out waiting for the Crystal chat service."
                }
                _ => "The connection to Crystal chat was interrupted.",
            }
        } else {
            "Crystal chat closed before profile sign-in."
        };
        anyhow::anyhow!(message)
    })
}

fn roster(input: Login) -> Result<Vec<Row>> {
    let (session, pol) = authenticate(input)?;
    // No game files are needed until world entry. Use Vana's PC protocol baseline and no expansion ROMs.
    let version = crate::config::Config::default().client_version;
    let mut lobby = Lobby::connect(
        "127.0.0.1",
        pol::LOBBY_PORT,
        0,
        session,
        &[],
        &version,
        5,
        crate::dat::installed_mask(|_| false),
        Default::default(),
    )
    .map_err(|e| anyhow::anyhow!("Crystal lobby sign-in failed ({}).", crate::net::lobby::failure_code(&e)))?;
    lobby
        .crystal_rows(pol.crystal_tables())
        .map_err(|_| anyhow::anyhow!("Crystal could not return the character and world lists."))
}

pub fn run() -> Result<()> {
    let stdin = std::io::stdin();
    ensure!(!stdin.is_terminal(), "Use the Vana Crystal window to enter your credentials.");
    let input: Login =
        serde_json::from_reader(stdin.lock().take(4096)).map_err(|_| anyhow::anyhow!("Invalid Crystal request"))?;
    let result = match roster(input) {
        Ok(rows) => serde_json::json!({"rows":rows}),
        Err(e) => serde_json::json!({"error":e.to_string()}),
    };
    println!("{result}");
    Ok(())
}

use crate::{
    client::{self, Drive},
    config::Config,
    dat::{self, DatIndex},
    net::{
        lobby::MapLogin,
        map::{blowfish::Blowfish, compress::Codec, session::build},
    },
};
use md5::{Digest, Md5};
use std::{
    net::{Ipv4Addr, UdpSocket},
    path::PathBuf,
    time::Duration,
};

pub enum Entry {
    Preview(MapLogin),
    Live(Box<Lobby>, Character),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    login: Login,
    check: bool,
    name: String,
    world: String,
    zone: u16,
}

fn installed(cfg: &Config, zone: u16) -> Result<Vec<u8>> {
    let dir = cfg.ffxi_dir();
    ensure!(
        !cfg.game_dir.join(".vana-installing").exists() && !cfg.game_dir.join(".download").exists(),
        "Wait for Vana to finish installation and patching."
    );
    ensure!(crate::config::game_files_missing(&dir).is_none(), "PC game files are missing.");
    let dll = std::fs::read(dat::ffximain(&dir))?;
    Codec::from_ffximain(&dll)?;
    let index = DatIndex::open_stock(&dir)?;
    let keys = dat::zone::Keys::from_ffximain(&dll)?;
    ensure!((1..256).contains(&zone), "Unsupported zone for the Crystal pilot.");
    let file = index.read(dat::zone::file_id(zone as u32))?;
    let scene = dat::zone::load_scene(&keys, &file)?;
    ensure!(
        !scene.meshes.is_empty() && !scene.textures.is_empty() && scene.collision.is_some(),
        "Incomplete zone data."
    );
    Ok(dll)
}

fn prepare(request: Request, cfg: &mut Config) -> Result<Entry> {
    use anyhow::Context;
    let dll = installed(cfg, request.zone)?;
    let version = crate::patch::applied_version(&cfg.ffxi_dir()).context("No PC version stamp.")?;
    ensure!(
        version.starts_with("30") && crate::patch::version_key(&version).is_some_and(|v| v >= (30260904, 1)),
        "Update the PC install first."
    );
    let mask = dat::installed(&cfg.ffxi_dir());
    ensure!(mask & 0x1f == 0x1f, "Missing expansion tables.");
    let (session, pol) = authenticate(request.login)?;
    let watch = std::sync::Arc::new(crate::net::lobby::Watch::default());
    let timer = watch.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        timer.give_up();
    });
    let mut lobby = Lobby::connect("127.0.0.1", pol::LOBBY_PORT, 0, session, &dll, &version, 5, mask, watch)
        .context("Crystal lobby login failed.")?;
    let rows = lobby.crystal_rows(pol.crystal_tables()).context("Unable to refresh the Crystal roster.")?;
    let matches: Vec<_> = rows.iter().filter(|r| r.name == request.name && r.world == request.world).collect();
    ensure!(
        matches.len() == 1 && matches[0].reason.is_empty() && matches[0].zone == request.zone,
        "Roster changed or unavailable. Refresh the roster."
    );
    let character = lobby.crystal_character(&request.name, &request.world).context("Unavailable account entry.")?;
    lobby.pol = Some(pol);
    cfg.client_version = version;
    Ok(Entry::Live(Box::new(lobby), character))
}

pub fn world() -> Result<()> {
    let stdin = std::io::stdin();
    ensure!(!stdin.is_terminal(), "Use the Mac window.");
    let req: Request =
        serde_json::from_reader(stdin.lock().take(4096)).map_err(|_| anyhow::anyhow!("Invalid request."))?;
    let account = req.login.id.trim().to_ascii_uppercase();
    let mut cfg = Config::load();
    let check = req.check;
    let entry = match prepare(req, &mut cfg) {
        Ok(e) => e,
        Err(e) => {
            println!("{}", serde_json::json!({"error":e.to_string()}));
            return Ok(());
        }
    };
    let drive = Drive {
        crystal: Some(entry),
        crystal_live: true,
        crystal_check: check,
        login: Some((account, String::new())),
        ..Default::default()
    };
    client::run(cfg, drive)
}

pub fn preview(out: PathBuf) -> Result<()> {
    let cfg = Config::load();
    let dll = installed(&cfg, 126)?;
    let codec = Codec::from_ffximain(&dll)?;
    let login = fixture(codec)?;
    let drive = Drive {
        crystal: Some(Entry::Preview(login)),
        preview: true,
        login: Some(("TEST0000".into(), String::new())),
        screenshot: Some(out),
        screenshot_after: 6.0,
        ..Default::default()
    };
    client::run(cfg, drive)
}

/// Disposable map peer for a local launch. No real account, IP or lobby session.
fn fixture(codec: Codec) -> Result<MapLogin> {
    let sock = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = sock.local_addr()?.port();
    sock.set_read_timeout(Some(Duration::from_secs(45)))?;
    let key = [0x37; 20];
    std::thread::spawn(move || {
        if let Err(e) = serve(sock, codec, key) {
            log::warn!("Crystal preview: {e}");
        }
    });
    Ok(MapLogin {
        char_id: 77,
        name: "Preview".into(),
        map: (Ipv4Addr::LOCALHOST, port),
        search: (Ipv4Addr::LOCALHOST, 0),
        key,
        old_key: None,
        lsb: None,
        pol: None,
    })
}

fn serve(sock: UdpSocket, codec: Codec, key: [u8; 20]) -> Result<()> {
    let mut buf = [0u8; 4096];
    let (n, peer) = sock.recv_from(&mut buf)?;
    ensure!(
        peer.ip().is_loopback()
            && n == 136
            && buf[28] == 10
            && buf[40..44] == 77u32.to_le_bytes()
            && &buf[112..116] == b"WIN\0",
        "Unexpected map login"
    );
    sock.connect(peer)?;
    sock.set_read_timeout(Some(Duration::from_secs(15)))?;
    let mut zone = build(10, &[0; 252]);
    zone[4] = 77;
    zone[8] = 1;
    zone[11] = 76;
    for (i, v) in [185.0f32, 19.0, -170.0].iter().enumerate() {
        zone[12 + 4 * i..16 + 4 * i].copy_from_slice(&v.to_le_bytes());
    }
    for o in [48, 66, 96] {
        zone[o] = 126;
    }
    zone[0x80] = 2;
    zone[132..139].copy_from_slice(b"Preview");
    zone[60..64].copy_from_slice(&1_800_000_000u32.to_le_bytes());
    for (i, value) in [0x101u16, 0x1000, 0x2008, 0x3008, 0x4008, 0x5008, 0x6000, 0x7000, 0x8000].iter().enumerate() {
        zone[68 + 2 * i..70 + 2 * i].copy_from_slice(&value.to_le_bytes());
    }
    let cipher = Blowfish::for_session_key(&key);
    for seq in 1..=200u16 {
        let mut sub = match seq {
            1 => std::mem::take(&mut zone),
            2 => build(0x01d, &[1, 0, 0, 0, 255, 255, 255, 255]),
            _ => build(0, &[0; 4]),
        };
        sub[2..4].copy_from_slice(&seq.to_le_bytes());
        let (mut body, bits) = codec.compress(&sub);
        body.extend_from_slice(&bits.to_le_bytes());
        body.extend_from_slice(&Md5::digest(&body));
        cipher.encrypt(&mut body);
        let mut frame = vec![0u8; 28];
        frame[..2].copy_from_slice(&seq.to_le_bytes());
        frame[2..4].copy_from_slice(&buf[..2]);
        frame.extend_from_slice(&body);
        sock.send(&frame)?;
        let len = sock.recv(&mut buf)?;
        if seq == 1 {
            ensure!(len >= 48, "Short game-ready datagram");
            cipher.decrypt(&mut buf[28..len]);
            let bits = u32::from_le_bytes(buf[len - 20..len - 16].try_into().unwrap());
            let data = codec.decompress(&buf[28..len - 20], bits)?;
            ensure!(data.first() == Some(&12), "Missing GameOK");
            log::info!("Crystal preview received GameOK");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::lobby::Session;
    use md5::{Digest, Md5};
    use std::{io::Write, net::TcpListener, time::Duration};

    fn tables() -> Tables {
        let mut tables = Tables::default();
        tables.handles[3] = true;
        let mut profile = [0u8; 104];
        profile[4] = 1;
        profile[5] = 3;
        profile[8] = 1;
        profile[12..16].copy_from_slice(&0x20025u32.to_le_bytes());
        profile[16..20].copy_from_slice(&701u32.to_le_bytes());
        tables.load_characters(&[profile]);
        tables
    }

    #[test]
    fn roster_stops_before_world_entry() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut characters = vec![0; 4 + 2 * 140];
            characters[0] = 2;
            // The first slot is empty.
            let row = &mut characters[144..];
            row[..4].copy_from_slice(&701u32.to_le_bytes());
            row[4..8].copy_from_slice(&0x20025u32.to_le_bytes());
            row[8] = 1;
            row[12..16].copy_from_slice(b"Test");
            row[28..33].copy_from_slice(b"World");
            row[73] = 15;
            let mut worlds = vec![0; 24];
            worlds[0] = 1;
            worlds[4] = 2;
            worlds[8..13].copy_from_slice(b"World");
            for (op, reply, body) in [(0x26, 5, vec![0; 24]), (0x1f, 0x20, characters), (0x24, 0x23, worlds)] {
                let mut n = [0; 4];
                socket.read_exact(&mut n).unwrap();
                let mut request = vec![0; u32::from_le_bytes(n) as usize - 4];
                socket.read_exact(&mut request).unwrap();
                assert_eq!(request[4], op);
                let mut packet = vec![0; 28 + body.len()];
                packet[..4].copy_from_slice(&((body.len() + 28) as u32).to_le_bytes());
                packet[4..8].copy_from_slice(b"IXFF");
                packet[8] = reply;
                packet[28..].copy_from_slice(&body);
                let digest = Md5::digest(&packet);
                packet[12..28].copy_from_slice(&digest);
                socket.write_all(&packet).unwrap();
            }
            assert_eq!(socket.read(&mut [0; 1]).unwrap(), 0);
        });
        let mut lobby = Lobby::connect(
            "127.0.0.1",
            port,
            0,
            Session::PlayOnline { auth_code: [0; 64], k16: [0; 16] },
            &[],
            "30261006_0",
            5,
            1,
            Default::default(),
        )
        .unwrap();
        let result = lobby.crystal_rows(&tables()).unwrap();
        drop(lobby);
        server.join().unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].reason, "");
        assert_eq!(result[0].level, 15);
        let text = serde_json::to_string(&result).unwrap();
        assert!(!text.contains("701") && !text.contains("content_id"));
    }

    #[test]
    fn conflicting_or_unlinked_entries_stay_disabled() {
        let mut r = [0; 140];
        r[4..8].copy_from_slice(&0x20025u32.to_le_bytes());
        let c = Character {
            content_id: 701,
            name: "Test".into(),
            world: "World".into(),
            status: 1,
            rename_required: false,
            race: 0,
            main_job: 1,
            main_level: 15,
            sub_job: 0,
            face: 0,
            nation: 0,
            size: 0,
            zone: 0,
            looks: [0; 8],
        };
        let reason = |t: &Tables| rows(std::slice::from_ref(&c), &[r], &[(2, "World".into())], t)[0].reason;
        let mut t = tables();
        assert_eq!(reason(&t), "");
        t.entries[0].linked = false;
        assert_eq!(reason(&t), "No linked handle");
        t.entries[0].ids[2] = 1;
        assert_eq!(reason(&t), "Profile mismatch");
        t.entries[1] = t.entries[0];
        assert_eq!(reason(&t), "Ambiguous content ID");
        assert_eq!(reason(&Tables::default()), "Missing profile entry");
    }

    #[test]
    fn invalid_login_never_reaches_network() {
        for (id, password) in [("bad", "secret"), ("ABCD1234", ""), ("ABCD1234", "1234567890123456")] {
            assert!(roster(Login { id: id.into(), password: password.into() }).is_err());
        }
    }

    #[test]
    fn world_requests_require_an_explicit_mode_and_selection() {
        let incomplete = r#"{"login":{"id":"TEST0000","password":"fake"},"world":"Local","name":"Preview","zone":126}"#;
        assert!(serde_json::from_str::<Request>(incomplete).is_err());
        let valid = incomplete.replace("126}", "126,\"check\":true}");
        assert!(serde_json::from_str::<Request>(&valid).unwrap().check);
        assert!(serde_json::from_str::<Request>(&valid.replace("126,", "126,\"host\":\"example.org\",")).is_err());
    }

    #[test]
    fn incomplete_install_stops_before_login() {
        let cfg = Config {
            game_dir: std::env::temp_dir().join(format!("vana-missing-{}", std::process::id())),
            ..Default::default()
        };
        assert!(installed(&cfg, 126).is_err());
    }
}
