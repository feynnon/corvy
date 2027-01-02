//! Who sends (sender.rs), tried with real programs: the one that always runs, and one
//! that does what the window does. Each is killed in the middle of something. The server
//! is made up: it has each number once, as Tuwunel does it, and may give no answer.
//! Every order of the steps is gone through elsewhere (outbox/every_order.rs); here it is
//! about the locks of macOS, the file and the connection.

mod corvy;

use corvy::{until, Program, Server, ADA};
use inbox::config::Owner;
use inbox::handed::hands_over;
use inbox::matrix::{text_message, Client};
use inbox::outbox::{Code, Field, File, Out, Outbox, Pace, Packed, Way, PACE};
use inbox::programs::May;
use inbox::sender;
use inbox::shelf::{Known, Shelf};
use inbox::store::Store;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Corvy {
    all: corvy::Corvy,
    /// What other programs hand over with. It never sends.
    door: Arc<Outbox>,
    /// What the window told the user about things that aren't right.
    told: Arc<Mutex<Vec<String>>>,
}

impl std::ops::Deref for Corvy {
    type Target = corvy::Corvy;
    fn deref(&self) -> &corvy::Corvy {
        &self.all
    }
}

impl Corvy {
    fn new() -> Corvy {
        Corvy::with(corvy::Corvy::new())
    }

    fn with(all: corvy::Corvy) -> Corvy {
        let door = Outbox::open(Shelf::new(all.folder().join("outbox.sqlite")), Box::new(Window::new(all.folder())), PACE);
        Corvy { all, door, told: Default::default() }
    }

    /// `a_window` below, in a program of its own.
    fn window(&self) -> Program {
        self.window_with(PACE.patience)
    }

    fn window_with(&self, patience: Duration) -> Program {
        let mut program = self.within(Command::new(std::env::current_exe().unwrap()));
        program.args(["a_window", "--exact", "--ignored", "--nocapture"]).env("PATIENCE", patience.as_millis().to_string()).stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut program = program.spawn().unwrap();
        let mut says = BufReader::new(program.stdout.take().unwrap()).lines();
        assert!(says.any(|line| line.unwrap().contains("it is open")));
        let told = self.told.clone();
        std::thread::spawn(move || says.map_while(Result::ok).filter(|line| line.starts_with("trouble: ")).for_each(|line| told.lock().unwrap().push(line)));
        Program(program)
    }

    fn hands_over(&self, number: &str) {
        let out = Out { by: Some("Phone".into()), ..out(number) };
        assert!(self.door.post(ADA, vec![out], None, Field::Stays), "it is written down");
    }

    fn went(&self, number: &str) -> bool {
        matches!(self.shelf.knows_of(number).unwrap(), Some(Known::Went(event)) if event == format!("${number}"))
    }
}

/// ↩ in the window.
fn presses(window: &mut Program, number: &str) {
    writeln!(window.0.stdin.as_mut().unwrap(), "{number}").unwrap();
}

fn out(number: &str) -> Out {
    let file = number.starts_with("file").then(|| File { id: format!("f-{number}"), name: "a.pdf".into(), ..Default::default() });
    Out { id: number.into(), at: jiff::Timestamp::now().as_millisecond(), text: format!("Hi {number}"), file, ..Default::default() }
}

/// The window's way. Only it has the files, and only as long as it runs.
struct Window {
    folder: PathBuf,
    files: Arc<Mutex<Vec<String>>>,
}

impl Window {
    fn new(folder: &Path) -> Window {
        Window { folder: folder.into(), files: Default::default() }
    }
}

impl Way for Window {
    fn pack(&self, _: &str, out: &Out) -> anyhow::Result<Packed> {
        let mut content = text_message(&out.text, None, None);
        content["window"] = true.into();
        Ok(Packed::Whole(content))
    }
    fn send(&self, chat: &str, out: &Out, content: &Value) -> anyhow::Result<String> {
        let owner: Owner = serde_json::from_str(&std::fs::read_to_string(self.folder.join("owner.json"))?)?;
        let gives = || Client::new(&owner.homeserver, &owner.access_token).send_message(chat, content, &out.id);
        match Store::open_read(&self.folder.join("index.sqlite")) {
            Ok(store) => hands_over(&store, chat, &out.id, gives),
            Err(_) => gives(),
        }
    }
    fn still(&self, _: &str, file: &str, message: &str) -> bool {
        file == message || self.files.lock().unwrap().iter().any(|of| of == message)
    }
    fn done(&self, _: &str, _: bool) {}
    fn note(&self, _: &str, _: bool) {}
    fn tell(&self, said: &Value) {
        if !said["trouble"].is_null() {
            println!("\ntrouble: {}", said["trouble"]);
        }
    }
}

/// No test: the program that `Corvy::window` starts. Each line it reads is a number to
/// send, until it is killed.
#[test]
#[ignore]
fn a_window() {
    let Some(folder) = std::env::var_os("LOCAL_INBOX_DATA").map(PathBuf::from).filter(|folder| folder.join("owner.json").exists()) else { return };
    assert!(folder.starts_with(std::env::temp_dir()), "never where somebody's messages are");
    let way = Window::new(&folder);
    let files = way.files.clone();
    let patience = Duration::from_millis(std::env::var("PATIENCE").unwrap().parse().unwrap());
    let outbox = Outbox::open(Shelf::new(folder.join("outbox.sqlite")), Box::new(way), Pace { patience, ..PACE });
    sender::window(&outbox, &folder);
    println!("\nit is open");
    for number in std::io::stdin().lines() {
        let out = out(&number.unwrap());
        files.lock().unwrap().push(out.id.clone());
        outbox.post(ADA, vec![out], None, Field::Emptied);
    }
}

fn is_open(folder: &Path) -> bool {
    !sender::is_closed(folder)
}

#[test]
fn what_others_hand_over_goes_without_a_window_and_once_if_the_program_dies() {
    let corvy = Corvy::new();
    corvy.hands_over("1");
    let service = corvy.service();
    until("what lay there goes", || corvy.went("1"));
    corvy.hands_over("2");
    until("what comes goes too", || corvy.went("2"));
    // It is killed while it waits for the answer, and the server has the message.
    corvy.server.hangs(true);
    corvy.hands_over("3");
    corvy.hands_over("4");
    until("it is asked", || corvy.server.seen().asked.contains(&"3".to_string()));
    drop(service);
    corvy.server.hangs(false);
    assert!(!corvy.went("3"));
    let _service = corvy.service();
    until("the same goes again", || corvy.went("3") && corvy.went("4"));
    assert_eq!(corvy.server.got(), ["Hi 1", "Hi 2", "Hi 3", "Hi 4"]);
    // Not even the third is asked for again if the index hears of it first.
    let asked = corvy.server.seen().asked.clone();
    assert!(asked == ["1", "2", "3", "3", "4"] || asked == ["1", "2", "3", "4"], "each once, but for the one it was killed with: {asked:?}");
}

/// Before Corvy ends a bridge: what it gets then would be lost (setup/last_words.rs).
#[test]
fn nothing_goes_to_a_bridge_that_is_being_ended() {
    let corvy = Corvy::new();
    let _service = corvy.service();
    corvy.hands_over("1");
    until("it goes, and the index knows the network", || corvy.went("1"));
    let (ends, other) = (bridge(&corvy, "whatsapp"), bridge(&corvy, "signal"));
    other.lock().unwrap();
    corvy.hands_over("2");
    until("another network's has nothing to do with it", || corvy.went("2"));
    ends.lock().unwrap();
    corvy.hands_over("3");
    std::thread::sleep(Duration::from_secs(1));
    assert!(!corvy.went("3") && corvy.server.seen().asked == ["1", "2"]);
    // A window that opens meanwhile takes over at once, so that the other networks go on.
    let mut window = corvy.window();
    presses(&mut window, "file4");
    let signals = Out { by: Some("Phone".into()), ..out("5") };
    drop(other);
    assert!(corvy.door.post(corvy::BEN, vec![signals], None, Field::Stays));
    until("the window sends", || corvy.went("5"));
    assert!(!corvy.went("3"), "its bridge hasn't ended");
    drop(ends);
    until("it runs again", || corvy.went("3") && corvy.went("file4"));
    assert_eq!(corvy.server.seen().asked, ["1", "2", "5", "3", "file4"]);
}

/// The file by which one program alone ends this network's bridge.
fn bridge(corvy: &Corvy, network: &str) -> std::fs::File {
    let dir = corvy.folder().join("bridges").join(network);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::File::create(dir.join("sending.lock")).unwrap()
}

#[test]
fn a_window_takes_over_once_the_answer_is_there_and_gives_back_when_it_is_killed() {
    let corvy = Corvy::new();
    let _service = corvy.service();
    corvy.server.hangs(true);
    corvy.hands_over("1");
    until("it is asked", || corvy.server.seen().now == 1);
    let mut window = corvy.window();
    assert!(is_open(corvy.folder()));
    presses(&mut window, "2");
    presses(&mut window, "file3");
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(corvy.server.seen().asked, ["1"], "nobody overtakes what is out");
    corvy.server.hangs(false);
    until("the window goes on", || corvy.went("file3"));
    corvy.hands_over("4");
    until("the window sends what others hand over", || corvy.went("4"));
    assert_eq!(corvy.server.seen().got().into_iter().map(|(number, _, window)| (number, window)).collect::<Vec<_>>(),
        [("1", false), ("2", true), ("file3", true), ("4", true)]);
    // It is killed while it waits for the answer. The file is at the server by then, so
    // the other one can send the same message again. What had no time to get ready it
    // leaves for the next window.
    corvy.server.hangs(true);
    presses(&mut window, "file5");
    presses(&mut window, "6");
    until("it is asked", || corvy.server.seen().now == 1);
    corvy.hands_over("7");
    drop(window);
    corvy.server.hangs(false);
    until("the other one goes on", || corvy.went("7"));
    assert!(!is_open(corvy.folder()) && corvy.went("file5") && corvy.went("6"));
    let seen = corvy.server.seen();
    assert_eq!(seen.got().into_iter().skip(4).map(|(number, _, window)| (number, window)).collect::<Vec<_>>(), [("file5", true), ("6", false), ("7", false)]);
    // Not even that one is asked for again if the index hears of it first.
    assert!([7, 8].contains(&seen.asked.len()), "each once, but for the one it was killed with: {:?}", seen.asked);
    assert_eq!(seen.most, 1, "never two at the same time");
}

/// Only the window can make a recording ready. If it was closed before that, or updated, the
/// recording goes by itself once it is open again, and what came after it, after it.
#[test]
fn a_recording_waits_for_the_next_window() {
    let corvy = Corvy::new();
    let recording = |number: &str, ago: i64| {
        let one = out(number);
        Out { at: one.at - ago, file: Some(File { id: number.into(), name: "Voice".into(), looks: "voice".into(), ..Default::default() }), ..one }
    };
    let lies = |outs: Vec<Out>| corvy.shelf.change(ADA, &[], |lies| lies.outs.extend(outs)).unwrap();
    let left = || corvy.shelf.all().unwrap().into_iter().flat_map(|(_, lies)| lies.outs).collect::<Vec<_>>();
    corvy.shelf.programs(|all| all.push(inbox::programs::Program { key: "phone".into(), name: "Phone".into(), may: May::Yes, asked: 0, at: 1 })).unwrap();
    lies(vec![recording("1", 60_000)]);
    let _service = corvy.service();
    corvy.hands_over("2");
    corvy.server.seen().events.push((corvy::BEN.into(), json!({}))); // so that the index hears something
    std::thread::sleep(Duration::from_secs(6)); // it sends by then
    assert_eq!(left().iter().map(|o| (o.id.as_str(), o.failed.clone())).collect::<Vec<_>>(), [("1", None), ("2", None)]);
    let heard = || corvy.shelf.news("phone").unwrap().unwrap().into_iter().map(|(id, heard)| (id, heard.is)).collect::<Vec<_>>();
    let why = "Open Corvy on your Mac: the voice message before this one has to go first.";
    assert_eq!(heard(), [("2".into(), json!({ "state": "waits", "code": "away", "why": why }))], "whoever handed it in hears why");
    corvy.server.hangs(true);
    let window = corvy.window();
    until("now it only waits for its turn", || heard() == [("2".into(), json!({ "state": "waits" }))]);
    corvy.server.hangs(false);
    until("both go, in their order", || corvy.went("1") && corvy.went("2"));
    assert_eq!(corvy.server.got(), ["Hi 1", "Hi 2"]);
    assert_eq!(heard()[0].1["state"], "sent");
    // After ten minutes it doesn't go by itself any more, and nothing waits for it.
    drop(window);
    lies(vec![recording("3", 588_000)]);
    corvy.hands_over("4");
    until("the one after it goes", || corvy.went("4"));
    let left = left();
    assert_eq!(left.iter().map(|o| (o.id.as_str(), o.failed.as_deref(), o.code, o.lost)).collect::<Vec<_>>(), [("3", Some("Corvy was closed before it went out."), Some(Code::Late), false)]);
}

/// What is wrong with the others the window says, however it comes to know of it.
#[test]
fn the_window_says_that_another_one_hangs_or_found_something_broken() {
    let corvy = Corvy::new();
    let told = |what: &str| corvy.told.lock().unwrap().iter().any(|said| said.contains(what));
    let sends = std::fs::File::create(corvy.folder().join("sending.lock")).unwrap();
    sends.lock().unwrap();
    let mut window = corvy.window_with(Duration::from_millis(500));
    presses(&mut window, "1");
    until("it says why nothing goes", || told("stuck"));
    assert!(corvy.server.got().is_empty() && !told("true"));
    drop(sends);
    until("it goes on by itself", || corvy.went("1"));
    // Somebody found the file broken, and the next one has taken its place.
    std::fs::File::create(corvy.folder().join("outbox-2.sqlite")).unwrap();
    corvy.shelf.change(ADA, &[], |lies| lies.outs.push(out("2"))).unwrap();
    until("it hears of it", || told("true"));
    until("and sends what lies in the new one", || corvy.went("2"));
}

/// The answer got lost, and Corvy gave up: it stands there as not sent, but it was.
#[test]
fn what_the_index_has_is_known_to_have_arrived() {
    let corvy = Corvy::new();
    let mut window = corvy.window(); // so that the other one doesn't send
    presses(&mut window, "0");
    until("it is there", || corvy.went("0"));
    corvy.server.has("1", "Hi 1");
    let failed = |number: &str| Out { failed: Some("No answer.".into()), code: Some(Code::Away), unsure: true, ..out(number) };
    corvy.shelf.change(ADA, &[], |lies| lies.outs = vec![failed("1"), failed("2")]).unwrap();
    let _service = corvy.service();
    until("it is found", || corvy.went("1"));
    let left = corvy.shelf.all().unwrap().remove(0).1.outs;
    assert_eq!(left.iter().map(|o| (o.id.as_str(), o.failed.is_some())).collect::<Vec<_>>(), [("2", true)]);
    assert_eq!(corvy.server.seen().asked, ["0"], "and nothing goes by itself");
}

/// Tuwunel itself, in a folder of its own.
struct Tuwunel {
    program: Option<Program>,
    at: String,
    dir: tempfile::TempDir,
}

impl Tuwunel {
    fn new() -> Tuwunel {
        let dir = tempfile::tempdir().unwrap();
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let folder = dir.path().to_str().unwrap();
        std::fs::create_dir(dir.path().join("appservices")).unwrap();
        std::fs::write(dir.path().join("registration-token"), "made-up").unwrap();
        let config = include_str!("../../../config/tuwunel.toml.in").replace("@DATA@", folder).replace("@SECRETS@", folder).replace("@SERVER_PORT@", &port.to_string());
        std::fs::write(dir.path().join("tuwunel.toml"), config).unwrap();
        let mut server = Tuwunel { program: None, at: format!("http://127.0.0.1:{port}"), dir };
        server.starts_anew();
        server
    }

    fn starts_anew(&mut self) {
        self.program = None; // it is killed, and lets go of its database
        let path = std::env::var_os("TUWUNEL").expect("TUWUNEL says where its program is");
        let program = Command::new(path).arg("--config").arg(self.dir.path().join("tuwunel.toml")).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        self.program = Some(Program(program));
        until("the server answers", || ureq::get(&format!("{}/_matrix/client/versions", self.at)).call().is_ok());
    }

    fn asks(&self, how: &str, what: &str, token: &str, body: Value) -> Value {
        let asked = ureq::request(how, &format!("{}/_matrix/client/v3/{what}", self.at)).set("Authorization", &format!("Bearer {token}"));
        match asked.send_json(body) {
            Ok(answer) | Err(ureq::Error::Status(401, answer)) => answer.into_json().unwrap(),
            Err(e) => panic!("{what}: {e}"),
        }
    }
}

/// What the made-up server above does, by the real one: each number once, also after it
/// was killed. But only for the same login: `window` and `index` have the same one.
/// TUWUNEL=/path/to/tuwunel cargo test -p inbox --test sending the_real_server -- --ignored
#[test]
#[ignore = "needs Tuwunel"]
fn the_real_server_has_each_number_once() {
    let mut server = Tuwunel::new();
    let (name, word) = ("owner", "a made-up password");
    let session = server.asks("POST", "register", "", json!({ "username": name, "password": word }))["session"].clone();
    let auth = json!({ "type": "m.login.registration_token", "token": "made-up", "session": session });
    let mut owner = server.asks("POST", "register", "", json!({ "username": name, "password": word, "auth": auth }));
    let token = owner["access_token"].as_str().unwrap().to_string();
    let room = server.asks("POST", "createRoom", &token, json!({ "name": "Ada" }))["room_id"].as_str().unwrap().to_string();
    let sends = |server: &Tuwunel, token: &str, number: &str| {
        Client::new(&server.at, token).send_message(&room, &text_message(&format!("Hi {number}"), None, None), number).unwrap()
    };
    let first = sends(&server, &token, "1");
    assert_eq!(sends(&server, &token, "1"), first);
    server.starts_anew();
    assert_eq!(sends(&server, &token, "1"), first, "it is written down");
    let login = json!({ "type": "m.login.password", "identifier": { "type": "m.id.user", "user": name }, "password": word });
    let other = server.asks("POST", "login", "", login)["access_token"].as_str().unwrap().to_string();
    assert_ne!(sends(&server, &other, "1"), first, "another login has numbers of its own");

    // The program that always runs, with the real server.
    owner["homeserver"] = server.at.clone().into();
    let corvy = Corvy::with(corvy::Corvy::with(tempfile::tempdir().unwrap(), Server::new(), &owner));
    let hands_over = |number: &str| corvy.door.post(&room, vec![out(number)], None, Field::Stays);
    let is = |number: &str| corvy.shelf.knows_of(number).unwrap();
    // This one it has already, and the answer got lost.
    corvy.shelf.change(&room, &[], |lies| lies.outs = vec![Out { failed: Some("No answer.".into()), unsure: true, ..out("1") }]).unwrap();
    let service = corvy.service();
    until("it finds it in the index", || is("1") == Some(Known::Went(first.clone())));
    let numbers: Vec<String> = (2..20).map(|n| n.to_string()).collect();
    numbers.iter().take(9).for_each(|n| assert!(hands_over(n)));
    until("some have gone", || matches!(is("4"), Some(Known::Went(_))));
    drop(service); // in the middle of the others
    numbers.iter().skip(9).for_each(|n| assert!(hands_over(n)));
    let _service = corvy.service();
    until("all have gone", || matches!(is("19"), Some(Known::Went(_))));
    let there = server.asks("GET", &format!("rooms/{}/messages?dir=f&limit=200", inbox::matrix::encode(&room)), &token, json!({}));
    let texts: Vec<&str> = there["chunk"].as_array().unwrap().iter().filter_map(|m| m["content"]["body"].as_str()).collect();
    let once: Vec<String> = ["1", "1"].into_iter().map(String::from).chain(numbers).map(|n| format!("Hi {n}")).collect();
    assert_eq!(texts, once, "each once and in their order; the first also from the other login");

    // Whether it has more than a sync told: that is asked before a chat counts as read.
    let client = Client::new(&server.at, &token);
    let since = client.sync(None, 0, inbox::sync::FILTER).unwrap()["next_batch"].as_str().unwrap().to_string();
    assert!(!client.has_more(&room, &since).unwrap(), "all of it was told");
    sends(&server, &token, "20");
    assert!(client.has_more(&room, &since).unwrap());
}
