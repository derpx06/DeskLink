//! A stand-in for the phone, to try the installed helper with on a real Windows: it reads a script and says what comes back.
//!
//! `DESKLINK_STANDIN=C:\dl\fc` holds `key.pem` and `certificate.pem` (made at the first run), `script.txt` and `shot-*.ppm`.
//! `desklink_control-….exe a_standin --ignored --nocapture`

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use openssl::pkey::PKey;
use openssl::x509::X509;
use serde_json::{json, Value};

use crate::crypto::{self, Ephemeral};
use crate::link::tests::{hello, phone, someone, Phone};
use crate::link::Own;
use crate::pipe::Pipe;
use crate::wire::{self, Frame};

const DEVICE: &str = "standin";

#[derive(Default)]
struct Heard {
    peer: Vec<Value>,
    secure: Option<bool>,
    allowed: Option<bool>,
    picture: Option<(u32, u32, Vec<u8>)>,
    pictures: u32,
    gone: bool,
}

struct Standin {
    us: Own,
    home: PathBuf,
    pipe: Pipe,
    heard: Arc<(Mutex<Heard>, Condvar)>,
    link: Option<(Phone, u64, Instant)>,
    front: Option<u64>,
    /// Sealed input kept back by `keep`, for `replay`.
    kept: Vec<Value>,
}

impl Standin {
    fn wait<T>(&self, seconds: f32, mut found: impl FnMut(&mut Heard) -> Option<T>) -> Option<T> {
        let until = Instant::now() + Duration::from_secs_f32(seconds);
        let mut heard = self.heard.0.lock().unwrap();
        loop {
            if let Some(it) = found(&mut heard) {
                return Some(it);
            }
            let left = until.checked_duration_since(Instant::now())?;
            heard = self.heard.1.wait_timeout(heard, left).unwrap().0;
        }
    }

    fn say(&mut self, message: Value) -> bool {
        wire::write(&mut self.pipe, &Frame::Message(message)).is_ok()
    }

    fn step(&self, k: &str) -> Option<Value> {
        self.wait(3., |heard| {
            let at = heard.peer.iter().position(|body| body["k"] == k)?;
            Some(heard.peer.remove(at))
        })
    }

    fn shake_hands(&mut self) -> Result<(), &'static str> {
        let ours = Ephemeral::generate().unwrap();
        self.say(json!({ "peer": hello(&ours) }));
        let h2 = self.step("h2").ok_or("no h2")?;
        let helper = X509::from_der(&BASE64.decode(h2["cert"].as_str().unwrap()).unwrap()).unwrap();
        let link = phone(&self.us, &ours, &helper, &h2);
        self.say(json!({ "peer": link.fin }));
        let on = self.step("on").ok_or("no on")?;
        assert_eq!(
            crypto::open(&link.receive, 1, on["ct"].as_str().unwrap()).unwrap(),
            b"on"
        );
        self.link = Some((link, 0, Instant::now()));
        Ok(())
    }

    /// The helper's sealed words on what is in front, as far as they have come.
    fn hear_front(&mut self) {
        let Some((link, ..)) = &self.link else { return };
        let mut heard = self.heard.0.lock().unwrap();
        for body in std::mem::take(&mut heard.peer) {
            if body["k"] != "front" {
                continue;
            }
            let plain = crypto::open(
                &link.receive,
                body["n"].as_u64().unwrap(),
                body["ct"].as_str().unwrap(),
            )
            .unwrap();
            let words: Value = serde_json::from_slice(&plain).unwrap();
            println!("  front {words}");
            self.front = words["secure"]
                .as_bool()
                .unwrap()
                .then(|| words["front"].as_u64().unwrap());
        }
    }

    fn seal(&mut self, mut body: Value) -> Value {
        self.hear_front();
        let (link, number, since) = self.link.as_mut().expect("link first");
        *number += 1;
        body["at"] = json!(since.elapsed().as_millis() as i64);
        if let Some(front) = self.front {
            body["front"] = json!(front);
        }
        let sealed = crypto::seal(&link.send, *number, body.to_string().as_bytes()).unwrap();
        json!({ "input": { "sealed": *number, "ct": sealed } })
    }

    fn input(&mut self, body: Value) {
        let sealed = self.seal(body);
        self.say(sealed);
        std::thread::sleep(Duration::from_millis(30));
    }

    fn run(&mut self, line: &str) {
        let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
        let number = || rest.parse::<f32>().unwrap_or(1.);
        let said = match what {
            "link" => format!("{:?}", self.shake_hands()),
            "sleep" => {
                std::thread::sleep(Duration::from_secs_f32(number()));
                self.hear_front();
                String::new()
            }
            "secure" | "ordinary" => {
                let found = self.wait(number(), |heard| {
                    (heard.secure == Some(what == "secure")).then_some(())
                });
                self.hear_front();
                format!("{}", found.is_some())
            }
            // x y, in the pixels of the shown screen.
            "click" | "move" => {
                let at: Vec<f64> = rest.split(' ').map(|part| part.parse().unwrap()).collect();
                self.input(json!({ "x": at[0], "y": at[1] }));
                if what == "click" {
                    self.input(json!({ "x": at[0], "y": at[1], "singleclick": true }));
                }
                String::new()
            }
            "type" => {
                rest.chars()
                    .for_each(|c| self.input(json!({ "key": c.to_string() })));
                String::new()
            }
            // Any body at all.
            "send" => {
                self.input(serde_json::from_str(rest).unwrap());
                String::new()
            }
            "keep" => {
                let sealed = self.seal(serde_json::from_str(rest).unwrap());
                self.kept.push(sealed);
                String::new()
            }
            "replay" => {
                for sealed in self.kept.clone() {
                    self.say(sealed);
                }
                String::new()
            }
            "say" => format!("{}", self.say(serde_json::from_str(rest).unwrap())),
            "unseen" => {
                self.front = None;
                String::new()
            }
            "shot" => match self.wait(3., |heard| heard.picture.take()) {
                Some((width, height, pixels)) => {
                    let mut file = format!("P6 {width} {height} 255\n").into_bytes();
                    file.extend(pixels.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]));
                    std::fs::write(self.home.join(format!("shot-{rest}.ppm")), file).unwrap();
                    format!("{width}x{height}")
                }
                None => "NO PICTURE".into(),
            },
            "about" => {
                let heard = self.heard.0.lock().unwrap();
                format!(
                    "allowed {:?} secure {:?} pictures {} gone {}",
                    heard.allowed, heard.secure, heard.pictures, heard.gone
                )
            }
            _ => "UNKNOWN".into(),
        };
        println!("{line} -> {said}");
    }
}

fn session() -> u32 {
    let mut session = 0;
    unsafe {
        windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId(
            std::process::id(),
            &mut session,
        );
    }
    session
}

#[test]
#[ignore = "by hand: it presses keys on this computer"]
fn a_standin_does_what_the_script_says() {
    let home = PathBuf::from(std::env::var("DESKLINK_STANDIN").expect("DESKLINK_STANDIN"));
    let (key, certificate) = (home.join("key.pem"), home.join("certificate.pem"));
    if !key.exists() {
        let new = someone();
        std::fs::write(&key, new.key.private_key_to_pem_pkcs8().unwrap()).unwrap();
        std::fs::write(&certificate, new.certificate.to_pem().unwrap()).unwrap();
        std::fs::write(
            home.join("certificate.b64"),
            BASE64.encode(new.certificate.to_der().unwrap()),
        )
        .unwrap();
    }
    let us = Own {
        key: PKey::private_key_from_pem(&std::fs::read(key).unwrap()).unwrap(),
        certificate: X509::from_pem(&std::fs::read(certificate).unwrap()).unwrap(),
    };
    let script = std::fs::read_to_string(home.join("script.txt")).unwrap_or_default();
    if script.trim().is_empty() {
        return;
    }
    let pipe = match Pipe::connect(&wire::pipe_name(session())) {
        Ok(pipe) => pipe,
        Err(error) => return println!("no pipe: {error}"),
    };
    let heard: Arc<(Mutex<Heard>, Condvar)> = Arc::default();
    let (mut from, into) = (pipe.clone(), Arc::clone(&heard));
    std::thread::spawn(move || loop {
        let frame = wire::read(&mut from);
        let mut heard = into.0.lock().unwrap();
        match frame {
            Ok(Frame::Message(message)) => {
                if let Some(body) = message.get("peer") {
                    heard.peer.push(body.clone());
                } else {
                    println!("  heard {message}");
                    heard.secure = message
                        .get("secure")
                        .and_then(Value::as_bool)
                        .or(heard.secure);
                    heard.allowed = message
                        .get("allowed")
                        .and_then(Value::as_bool)
                        .or(heard.allowed);
                }
            }
            Ok(Frame::Picture {
                width,
                height,
                pixels,
            }) => {
                heard.picture = Some((width, height, pixels));
                heard.pictures += 1;
            }
            Err(error) => {
                println!("  the helper ended it: {error}");
                heard.gone = true;
            }
        }
        into.1.notify_all();
        if heard.gone {
            return;
        }
    });
    let mut standin = Standin {
        us,
        home,
        pipe,
        heard,
        link: None,
        front: None,
        kept: Vec::new(),
    };
    standin.say(json!({ "open": DEVICE }));
    standin.say(json!({ "screen": 0 }));
    for line in script
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        standin.run(line);
    }
}
